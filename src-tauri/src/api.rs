//! Tauri command layer: [`AppState`], every `#[tauri::command]` listed in
//! `docs/ARCHITECTURE.md`, and the `reader-status` / `apdu-log` events.
//!
//! # Threading and locks
//!
//! Every command that can block (PC/SC exchanges, Argon2 key derivation, file
//! I/O) runs on Tauri's blocking thread pool through [`blocking`], never on the
//! main thread. State lives behind three mutexes that are always taken in the
//! same order to rule out deadlocks:
//!
//! 1. `reader` (the PC/SC connection),
//! 2. `session` (the EV2 secure-messaging session),
//! 3. `vault`.
//!
//! Key references are resolved against the vault *before* the reader is
//! locked, and the monitor thread only ever takes the `session` lock.
//!
//! # Session rules
//!
//! * Any error other than [`AppError::Input`], [`AppError::ConfirmationRequired`]
//!   or [`AppError::Vault`] raised while talking to the tag drops the session:
//!   the PICC leaves the authenticated state on any secure-messaging error
//!   (datasheet §9.1.9), and reader errors mean the tag may be gone. Input,
//!   confirmation and vault errors are always raised before anything is sent.
//! * A raw APDU drops the session before it is sent (architecture rule 5).
//! * The session is tied to the card connection generation of the reader: a
//!   reconnect (tag removed, replaced or reset) drops it, and so does the
//!   monitor seeing the tag leave the field.
//! * Without a session, every tag command first selects the NDEF application.
//!   This resets any authentication left on the PICC (e.g. after a logout) and
//!   makes file and key commands target the application, not the PICC level.
//!
//! # Irreversible operations
//!
//! The confirmation phrases of architecture rule 3 are checked here, before any
//! APDU is sent; see [`CONFIRM_LOCK_FOREVER`] and the other `CONFIRM_*` constants.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{AppError, AppResult};
use crate::ntag::apdu::Transport;
use crate::ntag::commands::{self, KeyChangeOutcome, cmd};
use crate::ntag::crypto::Key16;
use crate::ntag::model::{
    self, ACCESS_FREE, CommMode, FileSettings, FileSettingsInput, VersionInfo,
};
use crate::ntag::ndef::{self, NdefInfo, NdefRecordInput};
use crate::ntag::originality::{self, OriginalityResult};
use crate::ntag::session::{self, Session};
use crate::ntag::sun::{self, SunTemplate, SunTemplateInput, SunVerifyRequest, SunVerifyResult};
use crate::reader::{MonitorHandle, PcscTransport, ReaderInfo, ReaderManager, ReaderStatus};
use crate::vault::{self, KeyStatus, Vault, VaultEntry, VaultStatus};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Event carrying a [`ReaderStatus`] whenever readers or tags change.
pub const EVENT_READER_STATUS: &str = "reader-status";
/// Event carrying an [`crate::reader::ApduLogEntry`] for every exchanged APDU.
pub const EVENT_APDU_LOG: &str = "apdu-log";
/// Event carrying a [`VaultStatus`] when the idle auto-lock locks the vault.
pub const EVENT_VAULT_STATUS: &str = "vault-status";

/// How often the background task applies the vault idle auto-lock.
const AUTO_LOCK_CHECK: Duration = Duration::from_secs(30);

/// Phrase required by `file_change_settings` when Change access becomes `F`.
pub const CONFIRM_LOCK_FOREVER: &str = "LOCK FOREVER";
/// Phrase required by `config_set_random_id`.
pub const CONFIRM_RANDOM_ID: &str = "RANDOM UID FOREVER";
/// Phrase required by `config_enable_lrp`.
pub const CONFIRM_LRP: &str = "LRP FOREVER";
/// Phrase required by `key_change` when the new key cannot be saved to the vault.
pub const CONFIRM_NO_BACKUP: &str = "NO BACKUP";
/// Phrase required by `file_change_settings` when Change access becomes `E`
/// (anyone could then change or lock the file settings without a key).
pub const CONFIRM_FREE_CHANGE: &str = "FREE CHANGE";
/// Phrase required by `config_failed_ctr` for a configuration that can block
/// key 0 for good (see [`failed_ctr_is_risky`]).
pub const CONFIRM_KEY_LOCKOUT: &str = "KEY LOCKOUT RISK";
/// A failed-auth limit below this, with the counter enabled, needs [`CONFIRM_KEY_LOCKOUT`].
const FAILED_CTR_SAFE_LIMIT: u16 = 10;
/// Factory TotFailCtrLimit, sent when the counter is disabled (the tag ignores it).
const FAILED_CTR_DEFAULT_LIMIT: u16 = 1000;
/// Factory TotFailCtrDecr, sent when the counter is disabled (the tag ignores it).
const FAILED_CTR_DEFAULT_DECREMENT: u16 = 10;
/// Phrase required by `apdu_raw` for native `ChangeKey`, `ChangeFileSettings`
/// and `SetConfiguration`.
pub const CONFIRM_RAW_RISK: &str = "RAW RISK";

/// Native commands that `apdu_raw` only sends with [`CONFIRM_RAW_RISK`].
const RAW_RISKY_COMMANDS: [u8; 3] = [
    cmd::CHANGE_KEY,
    cmd::CHANGE_FILE_SETTINGS,
    cmd::SET_CONFIGURATION,
];

/// SetConfiguration option: PICC configuration (Random ID).
const SET_CONFIG_PICC: u8 = 0x00;
/// SetConfiguration option: capability data (LRP).
const SET_CONFIG_CAPABILITIES: u8 = 0x05;
/// SetConfiguration option: failed authentication counter.
const SET_CONFIG_FAILED_CTR: u8 = 0x0A;

/// The NDEF file (file 02).
const NDEF_FILE_NO: u8 = 0x02;
/// Largest short APDU: header, Lc, 255 data bytes and Le.
const MAX_RAW_APDU: usize = 4 + 1 + 255 + 1;

// ---------------------------------------------------------------------------
// Types shared with the UI (src/lib/types.ts)
// ---------------------------------------------------------------------------

/// Reference to an AES key, as sent by the UI. Never derives `Debug`, so key
/// material cannot end up in logs.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum KeyRef {
    /// The factory default key (16 × `00`).
    Default,
    /// A key typed by the user, 32 hex characters.
    Hex {
        /// The key, hex.
        hex: String,
    },
    /// A key stored in the vault: the record `id` when given (any status),
    /// otherwise the active key, else the newest pending one.
    Vault {
        /// Tag UID, hex.
        uid: String,
        /// Key slot 0..4.
        #[serde(rename = "keyNo")]
        key_no: u32,
        /// Vault record id (`VaultKeyMeta.id`); `None` for the default record.
        #[serde(default)]
        id: Option<String>,
    },
}

/// Source of the new key in `key_change`.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum NewKeySource {
    /// Generate a random key with the OS CSPRNG (requires the vault).
    Random,
    /// Use this key, 32 hex characters.
    Hex {
        /// The key, hex.
        hex: String,
    },
}

impl Drop for KeyRef {
    fn drop(&mut self) {
        if let KeyRef::Hex { hex } = self {
            hex.zeroize();
        }
    }
}

impl Drop for NewKeySource {
    fn drop(&mut self) {
        if let NewKeySource::Hex { hex } = self {
            hex.zeroize();
        }
    }
}

/// Request of `key_change`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeKeyRequest {
    /// Key slot to change, 0..4.
    pub key_no: u32,
    /// The new key.
    pub new_key: NewKeySource,
    /// Current value of the key (required for slots 1..4).
    pub old_key: Option<KeyRef>,
    /// Key version to store with the new key, 0..255.
    pub new_key_version: u32,
    /// Key 0, used to authenticate first; `None` uses the current session.
    pub master_key: Option<KeyRef>,
    /// Note stored with the vault record.
    pub note: Option<String>,
}

/// Result of `key_change`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeKeyResult {
    /// Key slot that was changed.
    pub key_no: u8,
    /// Version written with the new key.
    pub new_key_version: u8,
    /// Whether the new key was saved to the vault before `ChangeKey`.
    pub saved_to_vault: bool,
    /// Whether authentication with the new key succeeded afterwards.
    pub verified: bool,
    /// Real UID (from `GetCardUID`) used for the vault entry.
    pub uid: String,
    /// Vault record id of the new key while it is still pending (not verified,
    /// or marking it active failed); use it to test or promote that record.
    pub pending_key_id: Option<String>,
    /// Human-readable summary.
    pub message: String,
}

/// Result of `ndef_read`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NdefReadInfo {
    /// The decoded NDEF file.
    #[serde(flatten)]
    pub info: NdefInfo,
    /// Whether the session was closed first so the tag applied SDM
    /// mirroring, as it does for a phone.
    pub session_dropped: bool,
}

/// The current secure-messaging session, as shown to the UI (no key bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    /// Key used to authenticate.
    pub key_no: u8,
    /// Transaction identifier, uppercase hex.
    pub ti: String,
    /// Command counter the next command will use.
    pub cmd_ctr: u16,
}

/// Result of `tag_info`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagInfo {
    /// UID from anticollision (random 4 bytes when Random ID is enabled).
    pub anticollision_uid: String,
    /// ATS, when the reader reports it.
    pub ats: Option<String>,
    /// Decoded `GetVersion`.
    pub version: VersionInfo,
    /// True when the UID looks random (4-byte UID or zero UID in GetVersion).
    pub random_id_likely: bool,
    /// Whether selecting the NDEF application succeeded.
    pub ndef_app_selected: bool,
}

/// Result of `file_read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileData {
    /// File number.
    pub file_no: u8,
    /// Offset of the first byte.
    pub offset: u32,
    /// Data, uppercase hex.
    pub data: String,
    /// Printable ASCII rendering (`.` for other bytes).
    pub ascii: String,
    /// Communication mode used for the read.
    pub comm_mode_used: CommMode,
}

/// Input of `sun_verify`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SunVerifyInput {
    /// URL produced by the tag.
    pub url: String,
    /// SDM settings as configured on the tag.
    pub sdm: model::SdmSettings,
    /// SDMMetaRead key, for encrypted PICCData.
    pub meta_read_key: Option<KeyRef>,
    /// SDMFileRead key, for SDMMAC and SDMENCFileData.
    pub file_read_key: Option<KeyRef>,
    /// Last accepted counter, for the replay check.
    pub last_counter: Option<u32>,
}

/// Result of `apdu_raw`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawApduResult {
    /// Response data without the status word, uppercase hex.
    pub data: String,
    /// Status word.
    pub sw: u16,
    /// Whether an authenticated session was dropped because of this APDU.
    pub session_dropped: bool,
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

/// An authenticated session together with the card connection it belongs to.
struct ActiveSession {
    session: Session,
    /// [`ReaderManager::card_generation`] when the session was created.
    generation: u64,
}

impl ActiveSession {
    fn info(&self) -> SessionInfo {
        SessionInfo {
            key_no: self.session.key_no(),
            ti: hex::encode_upper(self.session.ti()),
            cmd_ctr: self.session.cmd_ctr(),
        }
    }
}

/// State shared by all commands (managed by Tauri).
pub struct AppState {
    reader: Mutex<ReaderManager>,
    session: Mutex<Option<ActiveSession>>,
    vault: Mutex<Vault>,
    /// App config directory holding `settings.json`, when known.
    config_dir: Option<PathBuf>,
    monitor: Mutex<Option<MonitorHandle>>,
}

impl AppState {
    /// Creates the state. Nothing is contacted: PC/SC is used lazily. The last
    /// vault path is loaded from `<config_dir>/settings.json`.
    pub fn new(config_dir: Option<PathBuf>) -> Self {
        let mut vault = Vault::new();
        if let Some(dir) = &config_dir {
            vault.set_last_path(vault::load_last_vault_path(dir));
        }
        AppState {
            reader: Mutex::new(ReaderManager::new()),
            session: Mutex::new(None),
            vault: Mutex::new(vault),
            config_dir,
            monitor: Mutex::new(None),
        }
    }

    /// Routes every APDU log entry to the `apdu-log` event and starts the
    /// reader monitor, which emits `reader-status` and drops the session when
    /// the tag leaves the field.
    pub fn start_background(&self, app: &AppHandle) -> AppResult<()> {
        let log_app = app.clone();
        lock(&self.reader).set_apdu_observer(Some(Box::new(move |entry| {
            // Emitting only fails when the app is shutting down.
            let _ = log_app.emit(EVENT_APDU_LOG, entry);
        })));

        let monitor_app = app.clone();
        let handle = lock(&self.reader).spawn_monitor(move |status: ReaderStatus| {
            if (status.connected.is_none() || !status.card_present)
                && let Some(state) = monitor_app.try_state::<AppState>()
            {
                state.clear_session();
            }
            let _ = monitor_app.emit(EVENT_READER_STATUS, status);
        })?;
        *lock(&self.monitor) = Some(handle);

        // The idle auto-lock is otherwise only applied when a command touches
        // the vault: check it periodically so an idle app does not keep the
        // key in memory, and tell the UI.
        let lock_app = app.clone();
        std::thread::Builder::new()
            .name("vault-auto-lock".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(AUTO_LOCK_CHECK);
                    let Some(state) = lock_app.try_state::<AppState>() else {
                        continue;
                    };
                    let locked = {
                        let mut vault = lock(&state.vault);
                        vault.enforce_auto_lock().then(|| vault.status())
                    };
                    if let Some(status) = locked {
                        let _ = lock_app.emit(EVENT_VAULT_STATUS, status);
                    }
                }
            })
            .map_err(|e| AppError::Io(format!("Cannot start the vault auto-lock timer: {e}")))?;
        Ok(())
    }

    fn lock_session(&self) -> MutexGuard<'_, Option<ActiveSession>> {
        match self.session.lock() {
            Ok(g) => g,
            // A panic in the middle of a command: the counters may be out of
            // sync, so the session is discarded.
            Err(poisoned) => {
                let mut g = poisoned.into_inner();
                *g = None;
                g
            }
        }
    }

    fn clear_session(&self) {
        *self.lock_session() = None;
    }

    fn session_info(&self) -> Option<SessionInfo> {
        self.lock_session().as_ref().map(ActiveSession::info)
    }

    fn remember_vault_path(&self, path: &Path) {
        if let Some(dir) = &self.config_dir {
            // Losing the "last path" convenience must not fail the operation.
            let _ = vault::save_last_vault_path(dir, path);
        }
    }

    /// Resolves a key reference (vault lookups take the vault lock briefly).
    fn resolve_key(&self, key: &KeyRef) -> AppResult<Zeroizing<Key16>> {
        match key {
            KeyRef::Default => Ok(Zeroizing::new([0u8; 16])),
            KeyRef::Hex { hex } => parse_key_hex(hex),
            KeyRef::Vault { uid, key_no, id } => {
                let key_no = key_no_arg(*key_no)?;
                lock(&self.vault).reveal_key_bytes(uid, key_no, id.as_deref())
            }
        }
    }

    fn resolve_opt(&self, key: Option<&KeyRef>) -> AppResult<Option<Zeroizing<Key16>>> {
        key.map(|k| self.resolve_key(k)).transpose()
    }

    /// Runs `f` against the tag on the selected reader with the current
    /// session, applying the session rules described in the module docs.
    fn with_card<R>(&self, f: impl FnOnce(&mut Card<'_>) -> AppResult<R>) -> AppResult<R> {
        let mut reader = lock(&self.reader);
        let mut transport = match reader.transport() {
            Ok(t) => t,
            Err(e) => {
                self.clear_session();
                return Err(e);
            }
        };
        let generation = transport.card_generation();
        let mut session = self.lock_session();
        if session.as_ref().is_some_and(|s| s.generation != generation) {
            *session = None;
        }
        let mut card = Card {
            t: &mut transport,
            session: &mut session,
            generation,
            vault: &self.vault,
        };
        card.run(f)
    }
}

/// Locks a mutex, recovering from poisoning (the protected data stays usable:
/// the reader and vault keep their own invariants on every exit path).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `f` on the blocking thread pool with the managed [`AppState`].
async fn blocking<R, F>(app: AppHandle, f: F) -> AppResult<R>
where
    R: Send + 'static,
    F: FnOnce(&AppState) -> AppResult<R> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        let state = app
            .try_state::<AppState>()
            .ok_or_else(|| AppError::Io("Application state is not ready".into()))?;
        f(&state)
    })
    .await
    .map_err(|e| AppError::Io(format!("Background task failed: {e}")))?
}

// ---------------------------------------------------------------------------
// Card context
// ---------------------------------------------------------------------------

/// A transport that can label the APDUs it sends in the log.
trait LabeledTransport: Transport {
    fn set_log_label(&mut self, label: &str);
}

impl LabeledTransport for PcscTransport<'_> {
    fn set_log_label(&mut self, label: &str) {
        self.set_label(Some(label.to_owned()));
    }
}

/// Everything a tag operation needs: the transport, the session slot and the
/// vault (for the key-change flow).
struct Card<'a> {
    t: &'a mut dyn LabeledTransport,
    session: &'a mut Option<ActiveSession>,
    generation: u64,
    vault: &'a Mutex<Vault>,
}

impl Card<'_> {
    /// Runs `f` and drops the session if it fails with an error that may have
    /// been raised after something was sent.
    fn run<R>(&mut self, f: impl FnOnce(&mut Self) -> AppResult<R>) -> AppResult<R> {
        let r = f(self);
        if let Err(e) = &r
            && invalidates_session(e)
        {
            *self.session = None;
        }
        r
    }

    fn label(&mut self, label: &str) {
        self.t.set_log_label(label);
    }

    /// The transport and the session, borrowed together.
    fn parts(&mut self) -> (&mut dyn Transport, Option<&mut Session>) {
        (&mut *self.t, self.session.as_mut().map(|s| &mut s.session))
    }

    fn session_key_no(&self) -> Option<u8> {
        self.session.as_ref().map(|s| s.session.key_no())
    }

    fn set_session(&mut self, session: Session) {
        *self.session = Some(ActiveSession {
            session,
            generation: self.generation,
        });
    }

    /// The session, or an input error asking the user to authenticate.
    fn require_session(&mut self, what: &str) -> AppResult<(&mut dyn Transport, &mut Session)> {
        match self.session.as_mut() {
            Some(s) => Ok((&mut *self.t, &mut s.session)),
            None => Err(AppError::input(format!(
                "{what} needs an authenticated session. Authenticate first."
            ))),
        }
    }

    /// The session, which must be authenticated with key 0.
    fn require_key0(&mut self, what: &str) -> AppResult<(&mut dyn Transport, &mut Session)> {
        match self.session_key_no() {
            Some(0) => self.require_session(what),
            Some(k) => Err(AppError::input(format!(
                "{what} needs a session authenticated with key 0 (the current session uses key {k})."
            ))),
            None => Err(AppError::input(format!(
                "{what} needs a session authenticated with key 0. Authenticate first."
            ))),
        }
    }

    /// Without a session, selects the NDEF application (see module docs).
    fn prepare(&mut self) -> AppResult<()> {
        if self.session.is_none() {
            self.label("ISOSelectFile NDEF application");
            commands::select_ndef_app(&mut *self.t)?;
        }
        Ok(())
    }

    /// Selects the NDEF application and runs `AuthenticateEV2First`; the new
    /// session replaces the current one (which is dropped first).
    fn authenticate(&mut self, key_no: u8, key: &Key16) -> AppResult<SessionInfo> {
        *self.session = None;
        self.label("ISOSelectFile NDEF application");
        commands::select_ndef_app(&mut *self.t)?;
        self.label(&format!("AuthenticateEV2First key {key_no}"));
        let s = session::authenticate_ev2_first(&mut *self.t, key_no, key)?;
        self.set_session(s);
        self.session
            .as_ref()
            .map(ActiveSession::info)
            .ok_or_else(|| AppError::protocol("Session missing after authentication"))
    }

    fn get_file_settings(&mut self, file_no: u8) -> AppResult<FileSettings> {
        self.prepare()?;
        self.label("GetFileSettings");
        let (t, s) = self.parts();
        let raw = commands::get_file_settings(t, s, file_no)?;
        model::decode_file_settings(file_no, &raw)
    }
}

/// Whether `e` means the PICC may have left the authenticated state.
fn invalidates_session(e: &AppError) -> bool {
    !matches!(
        e,
        AppError::Input(_) | AppError::ConfirmationRequired(_) | AppError::Vault(_)
    )
}

// ---------------------------------------------------------------------------
// Argument helpers (pure)
// ---------------------------------------------------------------------------

fn key_no_arg(key_no: u32) -> AppResult<u8> {
    u8::try_from(key_no)
        .ok()
        .filter(|&k| k <= model::MAX_KEY_NO)
        .ok_or_else(|| AppError::input(format!("Key number must be 0..4, got {key_no}")))
}

fn file_no_arg(file_no: u32) -> AppResult<u8> {
    u8::try_from(file_no)
        .ok()
        .filter(|&f| f <= 0x1F)
        .ok_or_else(|| AppError::input(format!("File number must be 0..31, got {file_no}")))
}

fn byte_arg(v: u32, what: &str) -> AppResult<u8> {
    u8::try_from(v).map_err(|_| AppError::input(format!("{what} must be 0..255, got {v}")))
}

/// Parses hex, ignoring whitespace. Empty input gives an empty vector.
fn parse_hex(s: &str, what: &str) -> AppResult<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err(AppError::input(format!(
            "{what} must have an even number of hex digits"
        )));
    }
    hex::decode(&clean).map_err(|_| AppError::input(format!("{what} is not valid hex")))
}

/// Parses a 16-byte AES key. The error never repeats the input.
fn parse_key_hex(s: &str) -> AppResult<Zeroizing<Key16>> {
    let clean = Zeroizing::new(s.chars().filter(|c| !c.is_whitespace()).collect::<String>());
    let mut key = Zeroizing::new([0u8; 16]);
    if clean.len() != 32 || hex::decode_to_slice(clean.as_bytes(), &mut key[..]).is_err() {
        return Err(AppError::input(
            "A key must be exactly 32 hex characters (16 bytes)",
        ));
    }
    Ok(key)
}

fn random_key() -> Zeroizing<Key16> {
    let mut key = Zeroizing::new([0u8; 16]);
    rand::fill(&mut key[..]);
    key
}

/// Fails with [`AppError::ConfirmationRequired`] unless `confirm` is exactly `phrase`.
fn require_phrase(confirm: Option<&str>, phrase: &str, what: &str) -> AppResult<()> {
    if confirm == Some(phrase) {
        Ok(())
    } else {
        Err(AppError::ConfirmationRequired(format!(
            "{what} Type \"{phrase}\" to confirm."
        )))
    }
}

/// The confirmation phrases of `file_change_settings` (architecture rule 3).
fn check_settings_phrases(input: &FileSettingsInput, confirm: Option<&str>) -> AppResult<()> {
    if model::is_irreversible(input) {
        require_phrase(
            confirm,
            CONFIRM_LOCK_FOREVER,
            "Setting the Change access condition to Never (F) makes these file settings permanent.",
        )?;
    }
    if model::opens_change_access(input) {
        require_phrase(
            confirm,
            CONFIRM_FREE_CHANGE,
            "With Change access Free (E) anyone with a phone can change these file settings without a key, including locking them forever.",
        )?;
    }
    Ok(())
}

/// Printable ASCII rendering of `data`, `.` for anything else.
fn ascii_preview(data: &[u8]) -> String {
    data.iter()
        .map(|&b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                '.'
            }
        })
        .collect()
}

/// Communication mode a file command uses: Plain without a session; under a
/// session, the file's mode when the session key satisfies one of `conds`,
/// Plain when only free access (`E`) does (datasheet §8.2.3.3), else the
/// file's mode (the card will refuse the command).
fn file_access_mode(file_mode: CommMode, session_key: Option<u8>, conds: &[u8]) -> CommMode {
    match session_key {
        None => CommMode::Plain,
        Some(k) if conds.contains(&k) => file_mode,
        Some(_) if conds.contains(&ACCESS_FREE) => CommMode::Plain,
        Some(_) => file_mode,
    }
}

/// Checks the raw APDU rules: size, and the `RAW RISK` phrase for native
/// commands that can permanently change the tag.
fn check_raw_apdu(apdu: &[u8], confirm: Option<&str>) -> AppResult<()> {
    if apdu.len() < 4 {
        return Err(AppError::input(
            "An APDU needs at least 4 bytes (CLA INS P1 P2)",
        ));
    }
    if apdu.len() > MAX_RAW_APDU {
        return Err(AppError::input(format!(
            "APDU too long: {} bytes (at most {MAX_RAW_APDU} for a short APDU)",
            apdu.len()
        )));
    }
    if apdu[0] == 0x90 && RAW_RISKY_COMMANDS.contains(&apdu[1]) {
        require_phrase(
            confirm,
            CONFIRM_RAW_RISK,
            "This native command can change keys, file settings or the configuration permanently.",
        )?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tag operations (testable with MockTransport)
// ---------------------------------------------------------------------------

/// Reader pseudo-APDU `FF CA P1 00 00`; `None` unless the reader answers 9000.
fn reader_get_data(card: &mut Card<'_>, p1: u8, label: &str) -> AppResult<Option<Vec<u8>>> {
    card.label(label);
    let r = card.t.transmit(&[0xFF, 0xCA, p1, 0x00, 0x00])?;
    Ok((r.sw() == 0x9000 && !r.data.is_empty()).then_some(r.data))
}

fn op_tag_info(card: &mut Card<'_>) -> AppResult<TagInfo> {
    // Selecting the application below resets any authentication.
    *card.session = None;
    let uid = reader_get_data(card, 0x00, "GET DATA (UID)")?;
    let ats = reader_get_data(card, 0x01, "GET DATA (ATS)")?;
    card.label("ISOSelectFile NDEF application");
    let ndef_app_selected = match commands::select_ndef_app(&mut *card.t) {
        Ok(()) => true,
        Err(AppError::Card { .. }) => false,
        Err(e) => return Err(e),
    };
    card.label("GetVersion");
    let raw = commands::get_version(&mut *card.t, None)?;
    let version = model::decode_version(&raw)?;
    let random_id_likely = uid.as_ref().is_some_and(|u| u.len() == 4) || version.uid.is_none();
    let anticollision_uid = match &uid {
        Some(u) => hex::encode_upper(u),
        None => version.uid.clone().unwrap_or_default(),
    };
    Ok(TagInfo {
        anticollision_uid,
        ats: ats.map(hex::encode_upper),
        version,
        random_id_likely,
        ndef_app_selected,
    })
}

fn op_originality(card: &mut Card<'_>) -> AppResult<OriginalityResult> {
    if card.session.is_some() {
        card.label("GetCardUID");
        let (t, s) = card.require_session("GetCardUID")?;
        let uid = commands::get_card_uid(t, s)?;
        card.label("Read_Sig");
        let (t, s) = card.parts();
        let sig = commands::read_sig(t, s)?;
        return Ok(originality::check(&uid, Some(&sig)));
    }
    let uid = reader_get_data(card, 0x00, "GET DATA (UID)")?;
    card.prepare()?;
    let uid = match uid {
        Some(u) => u,
        None => {
            card.label("GetVersion");
            let v = model::decode_version(&commands::get_version(&mut *card.t, None)?)?;
            v.uid
                .as_deref()
                .map(|h| parse_hex(h, "UID"))
                .transpose()?
                .unwrap_or_default()
        }
    };
    if uid.len() != originality::UID_LEN {
        return Ok(OriginalityResult {
            uid: hex::encode_upper(&uid),
            signature: None,
            valid: None,
            message:
                "Random ID is enabled: authenticate first to read the real UID and the signature."
                    .into(),
        });
    }
    card.label("Read_Sig");
    match commands::read_sig(&mut *card.t, None) {
        Ok(sig) => Ok(originality::check(&uid, Some(&sig))),
        Err(AppError::Card { .. }) => Ok(originality::check(&uid, None)),
        Err(e) => Err(e),
    }
}

fn op_file_read(
    card: &mut Card<'_>,
    file_no: u8,
    offset: u32,
    length: u32,
    comm_mode: Option<CommMode>,
) -> AppResult<FileData> {
    let (mode, length) = if comm_mode.is_some() && length > 0 {
        card.prepare()?;
        (comm_mode.unwrap_or(CommMode::Plain), length)
    } else {
        let fs = card.get_file_settings(file_no)?;
        let mode = comm_mode.unwrap_or_else(|| {
            file_access_mode(
                fs.comm_mode,
                card.session_key_no(),
                &[fs.access.read, fs.access.read_write],
            )
        });
        let length = if length == 0 {
            fs.size.checked_sub(offset).ok_or_else(|| {
                AppError::input(format!(
                    "Offset {offset} is beyond the end of the file ({} bytes)",
                    fs.size
                ))
            })?
        } else {
            length
        };
        (mode, length)
    };
    let data = if length == 0 {
        Vec::new()
    } else {
        card.label("ReadData");
        let (t, s) = card.parts();
        commands::read_data(t, s, file_no, offset, length as usize, mode)?
    };
    Ok(FileData {
        file_no,
        offset,
        ascii: ascii_preview(&data),
        data: hex::encode_upper(&data),
        comm_mode_used: mode,
    })
}

fn op_file_write(
    card: &mut Card<'_>,
    file_no: u8,
    offset: u32,
    data: &[u8],
    comm_mode: Option<CommMode>,
) -> AppResult<()> {
    if data.is_empty() {
        return Err(AppError::input("Nothing to write"));
    }
    let mode = match comm_mode {
        Some(m) => {
            card.prepare()?;
            m
        }
        None => {
            let fs = card.get_file_settings(file_no)?;
            file_access_mode(
                fs.comm_mode,
                card.session_key_no(),
                &[fs.access.write, fs.access.read_write],
            )
        }
    };
    card.label("WriteData");
    let (t, s) = card.parts();
    commands::write_data(t, s, file_no, offset, data, mode)
}

fn op_file_change_settings(
    card: &mut Card<'_>,
    file_no: u8,
    input: &FileSettingsInput,
    confirm: Option<&str>,
) -> AppResult<FileSettings> {
    check_settings_phrases(input, confirm)?;
    model::validate_file_settings_input(file_no, input, None)?;
    let current = card.get_file_settings(file_no)?;
    model::validate_file_settings_input(file_no, input, Some(current.size))?;
    let encoded = model::encode_change_file_settings(input)?;
    let mode = match card.session_key_no() {
        None => CommMode::Plain,
        Some(k) if k == current.access.change => CommMode::Full,
        Some(_) if current.access.change == ACCESS_FREE => CommMode::Plain,
        Some(_) => CommMode::Full,
    };
    card.label("ChangeFileSettings");
    let (t, s) = card.parts();
    session::command(t, s, mode, cmd::CHANGE_FILE_SETTINGS, &[file_no], &encoded)?;
    // The tag holds the new settings from here on: a failed read-back must not
    // look like a refused change.
    card.get_file_settings(file_no).map_err(|e| {
        annotate(
            e,
            "ChangeFileSettings was accepted by the tag (the new settings are active); only re-reading them failed. Read the file settings again.",
        )
    })
}

fn op_file_get_counters(card: &mut Card<'_>, file_no: u8) -> AppResult<u32> {
    let fs = card.get_file_settings(file_no)?;
    let ctr_ret = fs.sdm.as_ref().map(|s| s.ctr_ret);
    let mode = match (card.session_key_no(), ctr_ret) {
        (None, _) => CommMode::Plain,
        (Some(k), Some(c)) if k == c => CommMode::Full,
        (Some(_), Some(c)) if c == ACCESS_FREE => CommMode::Plain,
        (Some(_), _) => CommMode::Full,
    };
    card.label("GetFileCounters");
    let (t, s) = card.parts();
    let r = session::command(t, s, mode, cmd::GET_FILE_COUNTERS, &[file_no], &[])?;
    match r.get(..3) {
        Some(&[a, b, c]) => Ok(u32::from_le_bytes([a, b, c, 0])),
        _ => Err(AppError::protocol("GetFileCounters response too short")),
    }
}

/// Whether `ndef_read` must end the session to read file 02 like a phone: the
/// tag applies SDM mirroring only in the not-authenticated state (datasheet
/// §9.3), and a phone can only read the file when read access is free.
fn ndef_read_needs_unauthenticated(fs: &FileSettings, has_session: bool) -> bool {
    has_session
        && fs.sdm_enabled
        && (fs.access.read == ACCESS_FREE || fs.access.read_write == ACCESS_FREE)
}

fn op_ndef_read(card: &mut Card<'_>) -> AppResult<NdefReadInfo> {
    let fs = card.get_file_settings(NDEF_FILE_NO)?;
    let session_dropped = ndef_read_needs_unauthenticated(&fs, card.session.is_some());
    if session_dropped {
        // Inside a session the tag returns the static template (zero
        // placeholders, no counter increment). Selecting the application
        // without a session resets the authentication.
        *card.session = None;
        card.prepare()?;
    }
    let mode = file_access_mode(
        fs.comm_mode,
        card.session_key_no(),
        &[fs.access.read, fs.access.read_write],
    );
    // One pass from offset 0 so SDM mirroring (outside a session) is applied consistently.
    card.label("ReadData NDEF file");
    let (t, s) = card.parts();
    let file = commands::read_data(t, s, NDEF_FILE_NO, 0, fs.size as usize, mode)?;
    Ok(NdefReadInfo {
        info: ndef::decode_t4t_file(&file)?,
        session_dropped,
    })
}

fn op_ndef_write(card: &mut Card<'_>, records: &[NdefRecordInput]) -> AppResult<NdefInfo> {
    let file = ndef::encode_t4t_file(records)?;
    let info = ndef::decode_t4t_file(&file)?;
    let fs = card.get_file_settings(NDEF_FILE_NO)?;
    if file.len() > fs.size as usize {
        return Err(AppError::input(format!(
            "The NDEF message needs {} bytes but file 02 holds {} bytes",
            file.len(),
            fs.size
        )));
    }
    let mode = file_access_mode(
        fs.comm_mode,
        card.session_key_no(),
        &[fs.access.write, fs.access.read_write],
    );
    // NLEN = 0 first, then the message, then the real NLEN (NFC Forum T4T).
    card.label("WriteData NLEN = 0");
    let (t, s) = card.parts();
    commands::write_data(t, s, NDEF_FILE_NO, 0, &[0, 0], mode)?;
    if file.len() > 2 {
        card.label("WriteData NDEF message");
        let (t, s) = card.parts();
        commands::write_data(t, s, NDEF_FILE_NO, 2, &file[2..], mode)?;
    }
    card.label("WriteData NLEN");
    let (t, s) = card.parts();
    commands::write_data(t, s, NDEF_FILE_NO, 0, &file[..2], mode)?;
    Ok(info)
}

fn op_key_get_version(card: &mut Card<'_>, key_no: u8) -> AppResult<u8> {
    card.prepare()?;
    card.label("GetKeyVersion");
    let (t, s) = card.parts();
    commands::get_key_version(t, s, key_no)
}

fn op_set_configuration(card: &mut Card<'_>, option: u8, data: &[u8], what: &str) -> AppResult<()> {
    let (t, s) = card.require_key0(what)?;
    commands::set_configuration(t, s, option, data)
}

/// Inputs of the key-change flow with every key already resolved.
struct KeyChangePlan {
    key_no: u8,
    version: u8,
    new_key: Zeroizing<Key16>,
    old_key: Option<Zeroizing<Key16>>,
    master_key: Option<Zeroizing<Key16>>,
    /// Whether the new key is saved to the vault (otherwise NO BACKUP was given).
    save_to_vault: bool,
    note: Option<String>,
}

/// Checks the key-change request and the vault/backup rules before anything
/// is sent, and resolves the keys.
fn plan_key_change(
    state: &AppState,
    req: &ChangeKeyRequest,
    confirm: Option<&str>,
) -> AppResult<KeyChangePlan> {
    let key_no = key_no_arg(req.key_no)?;
    let version = byte_arg(req.new_key_version, "Key version")?;
    if key_no != 0 && req.old_key.is_none() {
        return Err(AppError::input(format!(
            "The current value of key {key_no} is required to change it"
        )));
    }
    let save_to_vault = lock(&state.vault).is_unlocked();
    check_backup_rule(save_to_vault, &req.new_key, confirm)?;
    let new_key = match &req.new_key {
        NewKeySource::Random => random_key(),
        NewKeySource::Hex { hex } => parse_key_hex(hex)?,
    };
    Ok(KeyChangePlan {
        key_no,
        version,
        new_key,
        old_key: state.resolve_opt(req.old_key.as_ref())?,
        master_key: state.resolve_opt(req.master_key.as_ref())?,
        save_to_vault,
        note: req.note.clone(),
    })
}

/// Rule 4 and the `NO BACKUP` phrase: without an unlocked vault the user must
/// confirm, and a random key is refused because nobody would ever see it.
fn check_backup_rule(
    vault_unlocked: bool,
    new_key: &NewKeySource,
    confirm: Option<&str>,
) -> AppResult<()> {
    if vault_unlocked {
        return Ok(());
    }
    require_phrase(
        confirm,
        CONFIRM_NO_BACKUP,
        "The vault is locked, so the new key cannot be backed up before it is written.",
    )?;
    if matches!(new_key, NewKeySource::Random) {
        return Err(AppError::input(
            "A random key cannot be used without the vault: it would be lost. Generate a key, store it, and send it as hex.",
        ));
    }
    Ok(())
}

/// Appends a note to an error message, keeping the error kind and status word.
fn annotate(e: AppError, note: &str) -> AppError {
    match e {
        AppError::Card { sw, message } => AppError::Card {
            sw,
            message: format!("{message}. {note}"),
        },
        AppError::Protocol(m) => AppError::Protocol(format!("{m}. {note}")),
        AppError::Reader(m) => AppError::Reader(format!("{m} {note}")),
        AppError::Io(m) => AppError::Io(format!("{m}. {note}")),
        other => other,
    }
}

/// Appended to key-change failures after the new key was saved as pending.
const PENDING_NOTE: &str = "The new key stays in the vault as pending. The tag may hold either key: authenticate with the pending record (Vault or Keys view) and, if that works, mark it active.";

/// The save-first key change (architecture rule 4).
fn op_key_change(card: &mut Card<'_>, plan: &KeyChangePlan) -> AppResult<ChangeKeyResult> {
    let key_no = plan.key_no;

    // 1. A session with key 0.
    if let Some(master) = &plan.master_key {
        card.authenticate(0, master)?;
    }
    card.label("GetCardUID");
    let (t, s) = card.require_key0("ChangeKey")?;

    // 2. The real UID, even with Random ID enabled.
    let uid = hex::encode_upper(commands::get_card_uid(t, s)?);
    let new_hex = Zeroizing::new(hex::encode_upper(&plan.new_key[..]));

    // 3. Save first.
    let pending_id = if plan.save_to_vault {
        let entry = lock(card.vault).mark_pending(
            &uid,
            key_no,
            &new_hex,
            plan.version,
            plan.note.clone(),
        )?;
        entry.keys.last().map(|k| k.id.clone())
    } else {
        None
    };

    // 4. ChangeKey.
    card.label("ChangeKey");
    let (t, s) = card.require_key0("ChangeKey")?;
    let outcome = commands::change_key(
        t,
        s,
        key_no,
        &plan.new_key,
        plan.version,
        plan.old_key.as_deref(),
    )
    .map_err(|e| {
        if plan.save_to_vault {
            annotate(e, PENDING_NOTE)
        } else {
            e
        }
    })?;
    if outcome == KeyChangeOutcome::SessionEnded {
        *card.session = None;
    }

    // 5. Prove the new key by authenticating with it.
    let verified = card.authenticate(key_no, &plan.new_key).is_ok();
    if !verified {
        *card.session = None;
    }
    let mut extra = String::new();
    if verified && key_no != 0 {
        match &plan.master_key {
            Some(master) => {
                if card.authenticate(0, master).is_err() {
                    *card.session = None;
                    extra.push_str(" Re-authentication with key 0 failed; the session was closed.");
                }
            }
            None => extra.push_str(&format!(
                " The session is now authenticated with key {key_no}."
            )),
        }
    }

    // 6. Mark active and retire the old key.
    let mut message = match (verified, plan.save_to_vault) {
        (true, true) => format!(
            "Key {key_no} changed (version {}) and verified by authenticating with the new key. The vault entry for UID {uid} is now active.",
            plan.version
        ),
        (true, false) => format!(
            "Key {key_no} changed (version {}) and verified by authenticating with the new key. The key was NOT saved to a vault: make sure you stored it.",
            plan.version
        ),
        (false, true) => format!(
            "The tag accepted the new key {key_no}, but authentication with it failed. {PENDING_NOTE}"
        ),
        (false, false) => format!(
            "The tag accepted the new key {key_no}, but authentication with it failed. The key was not saved to a vault."
        ),
    };
    let mut still_pending = !verified;
    if verified
        && plan.save_to_vault
        && let Err(e) = lock(card.vault).mark_active(&uid, key_no, &new_hex)
    {
        still_pending = true;
        message.push_str(&format!(
            " Marking it active in the vault failed ({e}); it stays pending: mark that record active in the Vault view."
        ));
    }
    message.push_str(&extra);

    Ok(ChangeKeyResult {
        key_no,
        new_key_version: plan.version,
        saved_to_vault: plan.save_to_vault,
        verified,
        uid,
        pending_key_id: if still_pending { pending_id } else { None },
        message,
    })
}

fn op_apdu_raw(
    card: &mut Card<'_>,
    apdu: &[u8],
    confirm: Option<&str>,
) -> AppResult<RawApduResult> {
    check_raw_apdu(apdu, confirm)?;
    let session_dropped = card.session.take().is_some();
    card.label("Raw APDU");
    let r = card.t.transmit(apdu)?;
    Ok(RawApduResult {
        data: hex::encode_upper(&r.data),
        sw: r.sw(),
        session_dropped,
    })
}

// ---------------------------------------------------------------------------
// Commands: reader
// ---------------------------------------------------------------------------

/// Lists the PC/SC readers.
#[tauri::command]
pub async fn reader_list(app: AppHandle) -> AppResult<Vec<ReaderInfo>> {
    blocking(app, |st| lock(&st.reader).list()).await
}

/// Selects a reader (`None`: first reader whose name contains "PICC", else the first).
#[tauri::command]
pub async fn reader_connect(app: AppHandle, name: Option<String>) -> AppResult<ReaderStatus> {
    blocking(app, move |st| {
        let mut reader = lock(&st.reader);
        st.clear_session();
        reader.connect(name)
    })
    .await
}

/// Disconnects from the tag (resetting it) and clears the reader selection.
#[tauri::command]
pub async fn reader_disconnect(app: AppHandle) -> AppResult<ReaderStatus> {
    blocking(app, |st| {
        let mut reader = lock(&st.reader);
        st.clear_session();
        reader.disconnect()
    })
    .await
}

/// Current reader status.
#[tauri::command]
pub async fn reader_status(app: AppHandle) -> AppResult<ReaderStatus> {
    blocking(app, |st| lock(&st.reader).status()).await
}

// ---------------------------------------------------------------------------
// Commands: tag
// ---------------------------------------------------------------------------

/// Anticollision UID, ATS, decoded GetVersion; selects the NDEF application
/// (which ends any session).
#[tauri::command]
pub async fn tag_info(app: AppHandle) -> AppResult<TagInfo> {
    blocking(app, |st| st.with_card(op_tag_info)).await
}

/// `AuthenticateEV2First` with `key` in slot `key_no`.
#[tauri::command]
pub async fn auth(app: AppHandle, key_no: u32, key: KeyRef) -> AppResult<SessionInfo> {
    blocking(app, move |st| {
        let key_no = key_no_arg(key_no)?;
        let key = st.resolve_key(&key)?;
        st.with_card(|card| card.authenticate(key_no, &key))
    })
    .await
}

/// Forgets the session. The next command without a session re-selects the
/// application, which also resets the PICC.
#[tauri::command]
pub async fn auth_logout(app: AppHandle) -> AppResult<()> {
    blocking(app, |st| {
        st.clear_session();
        Ok(())
    })
    .await
}

/// The current session, if any.
#[tauri::command]
pub async fn session_info(app: AppHandle) -> AppResult<Option<SessionInfo>> {
    blocking(app, |st| Ok(st.session_info())).await
}

/// `GetCardUID` (needs a session): the real UID.
#[tauri::command]
pub async fn tag_get_card_uid(app: AppHandle) -> AppResult<String> {
    blocking(app, |st| {
        st.with_card(|card| {
            card.label("GetCardUID");
            let (t, s) = card.require_session("GetCardUID")?;
            Ok(hex::encode_upper(commands::get_card_uid(t, s)?))
        })
    })
    .await
}

/// Reads the NXP originality signature and verifies it.
#[tauri::command]
pub async fn originality_check(app: AppHandle) -> AppResult<OriginalityResult> {
    blocking(app, |st| st.with_card(op_originality)).await
}

// ---------------------------------------------------------------------------
// Commands: files
// ---------------------------------------------------------------------------

/// `GetFileSettings`, decoded.
#[tauri::command]
pub async fn file_get_settings(app: AppHandle, file_no: u32) -> AppResult<FileSettings> {
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        st.with_card(|card| card.get_file_settings(file_no))
    })
    .await
}

/// `ReadData`; `length` 0 reads to the end of the file; `comm_mode` `None`
/// follows the file settings and the session.
#[tauri::command]
pub async fn file_read(
    app: AppHandle,
    file_no: u32,
    offset: u32,
    length: u32,
    comm_mode: Option<CommMode>,
) -> AppResult<FileData> {
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        st.with_card(|card| op_file_read(card, file_no, offset, length, comm_mode))
    })
    .await
}

/// `WriteData` of `data_hex` at `offset`.
#[tauri::command]
pub async fn file_write(
    app: AppHandle,
    file_no: u32,
    offset: u32,
    data_hex: String,
    comm_mode: Option<CommMode>,
) -> AppResult<()> {
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        let data = parse_hex(&data_hex, "Data")?;
        st.with_card(|card| op_file_write(card, file_no, offset, &data, comm_mode))
    })
    .await
}

/// `ChangeFileSettings`; `confirm` must be `LOCK FOREVER` when Change becomes
/// `F` and `FREE CHANGE` when it becomes `E`.
/// Returns the settings read back from the tag.
#[tauri::command]
pub async fn file_change_settings(
    app: AppHandle,
    file_no: u32,
    input: FileSettingsInput,
    confirm: Option<String>,
) -> AppResult<FileSettings> {
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        // Checked here too, so a missing phrase never even touches the reader.
        check_settings_phrases(&input, confirm.as_deref())?;
        st.with_card(|card| op_file_change_settings(card, file_no, &input, confirm.as_deref()))
    })
    .await
}

/// `GetFileCounters`: the SDM read counter.
#[tauri::command]
pub async fn file_get_counters(app: AppHandle, file_no: u32) -> AppResult<u32> {
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        st.with_card(|card| op_file_get_counters(card, file_no))
    })
    .await
}

/// Reads and decodes the NDEF file (file 02) the way a phone does: with SDM
/// enabled and free read access, an open session is closed first so the tag
/// applies mirroring (`sessionDropped` tells the UI).
#[tauri::command]
pub async fn ndef_read(app: AppHandle) -> AppResult<NdefReadInfo> {
    blocking(app, |st| st.with_card(op_ndef_read)).await
}

/// Writes an NDEF message to file 02 (NLEN = 0, message, NLEN).
#[tauri::command]
pub async fn ndef_write(app: AppHandle, records: Vec<NdefRecordInput>) -> AppResult<NdefInfo> {
    blocking(app, move |st| {
        st.with_card(|card| op_ndef_write(card, &records))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: keys
// ---------------------------------------------------------------------------

/// `GetKeyVersion`.
#[tauri::command]
pub async fn key_get_version(app: AppHandle, key_no: u32) -> AppResult<u8> {
    blocking(app, move |st| {
        let key_no = key_no_arg(key_no)?;
        st.with_card(|card| op_key_get_version(card, key_no))
    })
    .await
}

/// A random AES-128 key from the OS CSPRNG, 32 uppercase hex characters.
#[tauri::command]
pub async fn key_generate() -> AppResult<String> {
    Ok(hex::encode_upper(&random_key()[..]))
}

/// The save-first key change (see architecture rule 4).
#[tauri::command]
pub async fn key_change(
    app: AppHandle,
    req: ChangeKeyRequest,
    confirm: Option<String>,
) -> AppResult<ChangeKeyResult> {
    blocking(app, move |st| {
        let plan = plan_key_change(st, &req, confirm.as_deref())?;
        st.with_card(|card| op_key_change(card, &plan))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: configuration
// ---------------------------------------------------------------------------

/// Enables Random ID (irreversible; needs `RANDOM UID FOREVER` and key 0).
#[tauri::command]
pub async fn config_set_random_id(app: AppHandle, confirm: Option<String>) -> AppResult<()> {
    blocking(app, move |st| {
        require_phrase(
            confirm.as_deref(),
            CONFIRM_RANDOM_ID,
            "Random ID cannot be disabled once enabled.",
        )?;
        st.with_card(|card| {
            card.label("SetConfiguration Random ID");
            // PICCConfig bit 1: UseRID.
            op_set_configuration(card, SET_CONFIG_PICC, &[0x02], "Enabling Random ID")
        })
    })
    .await
}

/// Switches the tag to LRP mode (irreversible; needs `LRP FOREVER` and key 0).
/// The AES session is dropped afterwards.
#[tauri::command]
pub async fn config_enable_lrp(app: AppHandle, confirm: Option<String>) -> AppResult<()> {
    blocking(app, move |st| {
        require_phrase(
            confirm.as_deref(),
            CONFIRM_LRP,
            "LRP mode cannot be disabled, and this tool only speaks AES mode.",
        )?;
        st.with_card(|card| {
            card.label("SetConfiguration LRP");
            // PDCap2: 4 bytes RFU, PDCap2.1 bit 1 = enable LRP, 3 bytes RFU, PDCap2.5, PDCap2.6.
            let data = [0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00];
            op_set_configuration(card, SET_CONFIG_CAPABILITIES, &data, "Enabling LRP")?;
            *card.session = None;
            Ok(())
        })
    })
    .await
}

/// Configures the failed authentication counter (needs key 0). A limit below
/// 10 or a decrement of 0 can block key 0 for good and needs `KEY LOCKOUT RISK`.
#[tauri::command]
pub async fn config_failed_ctr(
    app: AppHandle,
    enabled: bool,
    limit: u32,
    decrement: u32,
    confirm: Option<String>,
) -> AppResult<()> {
    blocking(app, move |st| {
        let data = failed_ctr_data(enabled, limit, decrement)?;
        if failed_ctr_is_risky(&data) {
            require_phrase(
                confirm.as_deref(),
                CONFIRM_KEY_LOCKOUT,
                "With this limit or decrement a few failed authentications can block key 0 permanently, and a blocked key 0 can never be recovered.",
            )?;
        }
        st.with_card(|card| {
            card.label("SetConfiguration failed-auth counter");
            op_set_configuration(
                card,
                SET_CONFIG_FAILED_CTR,
                &data,
                "Configuring the failed-auth counter",
            )
        })
    })
    .await
}

/// Option `0A` data: `FailedCtrOption || TotFailCtrLimit (LE) || TotFailCtrDecr (LE)`.
/// When disabling, the tag ignores limit and decrement, so the factory values
/// are sent whatever the UI passed.
fn failed_ctr_data(enabled: bool, limit: u32, decrement: u32) -> AppResult<[u8; 5]> {
    if !enabled {
        let [l0, l1] = FAILED_CTR_DEFAULT_LIMIT.to_le_bytes();
        let [d0, d1] = FAILED_CTR_DEFAULT_DECREMENT.to_le_bytes();
        return Ok([0, l0, l1, d0, d1]);
    }
    let limit = u16::try_from(limit)
        .ok()
        .filter(|&l| l > 0)
        .ok_or_else(|| AppError::input("The failed-auth limit must be 1..65535"))?;
    let decrement =
        u16::try_from(decrement).map_err(|_| AppError::input("The decrement must be 0..65535"))?;
    let [l0, l1] = limit.to_le_bytes();
    let [d0, d1] = decrement.to_le_bytes();
    Ok([1, l0, l1, d0, d1])
}

/// True when the encoded option `0A` data enables the counter with a limit
/// below 10 or a decrement of 0 (failures then accumulate forever): both can
/// block key 0 permanently (datasheet §8.2.3).
fn failed_ctr_is_risky(data: &[u8; 5]) -> bool {
    let limit = u16::from_le_bytes([data[1], data[2]]);
    let decrement = u16::from_le_bytes([data[3], data[4]]);
    data[0] & 1 == 1 && (limit < FAILED_CTR_SAFE_LIMIT || decrement == 0)
}

// ---------------------------------------------------------------------------
// Commands: SUN
// ---------------------------------------------------------------------------

/// Builds the NDEF file and SDM settings for a SUN URL template (pure).
#[tauri::command]
pub async fn sun_build_template(input: SunTemplateInput) -> AppResult<SunTemplate> {
    sun::build_template(&input)
}

/// The ChangeFileSettings command data (`FileOption || AccessRights || [SDM…]`,
/// without FileNo) for these settings, uppercase hex (pure). It is the exact
/// encoder `file_change_settings` sends, so the UI shows these bytes before an
/// irreversible change instead of computing its own.
#[tauri::command]
pub async fn file_settings_encode(input: FileSettingsInput) -> AppResult<String> {
    Ok(hex::encode_upper(model::encode_change_file_settings(&input)?))
}

/// Verifies a SUN URL offline.
#[tauri::command]
pub async fn sun_verify(app: AppHandle, input: SunVerifyInput) -> AppResult<SunVerifyResult> {
    blocking(app, move |st| {
        let meta = st.resolve_opt(input.meta_read_key.as_ref())?;
        let file = st.resolve_opt(input.file_read_key.as_ref())?;
        Ok(sun::verify(&SunVerifyRequest {
            url: &input.url,
            sdm: &input.sdm,
            meta_read_key: meta.as_deref(),
            file_read_key: file.as_deref(),
            last_counter: input.last_counter,
        }))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: console
// ---------------------------------------------------------------------------

/// Sends one raw APDU. Always drops the session; risky native commands need `RAW RISK`.
#[tauri::command]
pub async fn apdu_raw(
    app: AppHandle,
    hex: String,
    confirm: Option<String>,
) -> AppResult<RawApduResult> {
    blocking(app, move |st| {
        let apdu = parse_hex(&hex, "APDU")?;
        check_raw_apdu(&apdu, confirm.as_deref())?;
        st.with_card(|card| op_apdu_raw(card, &apdu, confirm.as_deref()))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: vault
// ---------------------------------------------------------------------------

/// Vault status (applies the idle auto-lock).
#[tauri::command]
pub async fn vault_status(app: AppHandle) -> AppResult<VaultStatus> {
    blocking(app, |st| Ok(lock(&st.vault).status())).await
}

/// Creates a new vault file and unlocks it.
#[tauri::command]
pub async fn vault_create(
    app: AppHandle,
    path: String,
    password: String,
) -> AppResult<VaultStatus> {
    blocking(app, move |st| {
        let password = Zeroizing::new(password);
        let path = PathBuf::from(path);
        let status = lock(&st.vault).create(&path, &password)?;
        st.remember_vault_path(&path);
        Ok(status)
    })
    .await
}

/// Opens and unlocks a vault file.
#[tauri::command]
pub async fn vault_open(app: AppHandle, path: String, password: String) -> AppResult<VaultStatus> {
    blocking(app, move |st| {
        let password = Zeroizing::new(password);
        let path = PathBuf::from(path);
        let status = lock(&st.vault).open(&path, &password)?;
        st.remember_vault_path(&path);
        Ok(status)
    })
    .await
}

/// Locks the vault, wiping the key and plaintext from memory.
#[tauri::command]
pub async fn vault_lock(app: AppHandle) -> AppResult<VaultStatus> {
    blocking(app, |st| Ok(lock(&st.vault).lock())).await
}

/// All entries, without key bytes.
#[tauri::command]
pub async fn vault_list(app: AppHandle) -> AppResult<Vec<VaultEntry>> {
    blocking(app, |st| lock(&st.vault).list()).await
}

/// One key of `uid` / `key_no`, as hex: the record `id` when given (any
/// status), otherwise the active key, else the newest pending one.
#[tauri::command]
pub async fn vault_reveal_key(
    app: AppHandle,
    uid: String,
    key_no: u32,
    id: Option<String>,
) -> AppResult<String> {
    blocking(app, move |st| {
        let key_no = key_no_arg(key_no)?;
        let key = lock(&st.vault).reveal(&uid, key_no, id.as_deref())?;
        Ok(key.as_str().to_owned())
    })
    .await
}

/// Sets the status of one key record (e.g. promotes a pending key proven on
/// the tag to active, which retires the previous active key of the slot).
#[tauri::command]
pub async fn vault_set_key_status(
    app: AppHandle,
    uid: String,
    key_no: u32,
    id: String,
    status: KeyStatus,
) -> AppResult<VaultEntry> {
    blocking(app, move |st| {
        let key_no = key_no_arg(key_no)?;
        lock(&st.vault).set_key_status(&uid, key_no, &id, status)
    })
    .await
}

/// Adds a key record to the vault.
#[tauri::command]
pub async fn vault_put_key(
    app: AppHandle,
    uid: String,
    key_no: u32,
    key_hex: String,
    version: u32,
    status: KeyStatus,
    note: Option<String>,
) -> AppResult<VaultEntry> {
    blocking(app, move |st| {
        let key_hex = Zeroizing::new(key_hex);
        let key_no = key_no_arg(key_no)?;
        let version = byte_arg(version, "Key version")?;
        lock(&st.vault).put_key(&uid, key_no, &key_hex, version, status, note)
    })
    .await
}

/// Sets the label and notes of an entry.
#[tauri::command]
pub async fn vault_set_label(
    app: AppHandle,
    uid: String,
    label: String,
    notes: String,
) -> AppResult<VaultEntry> {
    blocking(app, move |st| {
        lock(&st.vault).set_label(&uid, &label, &notes)
    })
    .await
}

/// Re-encrypts the vault under a new password.
#[tauri::command]
pub async fn vault_change_password(
    app: AppHandle,
    old_password: String,
    new_password: String,
) -> AppResult<VaultStatus> {
    blocking(app, move |st| {
        let old_password = Zeroizing::new(old_password);
        let new_password = Zeroizing::new(new_password);
        lock(&st.vault).change_password(&old_password, &new_password)
    })
    .await
}

/// Writes an encrypted copy of the vault to `dest_path`.
#[tauri::command]
pub async fn vault_backup(app: AppHandle, dest_path: String) -> AppResult<()> {
    blocking(app, move |st| lock(&st.vault).backup(Path::new(&dest_path))).await
}

// ---------------------------------------------------------------------------
// Tests (MockTransport only: no reader, no tag)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ntag::apdu::MockTransport;

    impl LabeledTransport for MockTransport {
        fn set_log_label(&mut self, _label: &str) {}
    }

    /// Runs `f` over a mock card with no session and a locked vault.
    fn run_mock<R>(
        script: &[(&str, &str)],
        session: Option<ActiveSession>,
        f: impl FnOnce(&mut Card<'_>) -> AppResult<R>,
    ) -> (AppResult<R>, Option<ActiveSession>, MockTransport) {
        let vault = Mutex::new(Vault::new());
        run_mock_with(MockTransport::new(script), session, &vault, f)
    }

    /// Runs `f` over the given mock transport, session and vault.
    fn run_mock_with<R>(
        mut t: MockTransport,
        session: Option<ActiveSession>,
        vault: &Mutex<Vault>,
        f: impl FnOnce(&mut Card<'_>) -> AppResult<R>,
    ) -> (AppResult<R>, Option<ActiveSession>, MockTransport) {
        let mut slot = session;
        let r = {
            let mut card = Card {
                t: &mut t,
                session: &mut slot,
                generation: 1,
                vault,
            };
            card.run(f)
        };
        (r, slot, t)
    }

    /// A unique temporary directory, removed on drop.
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "ntag424-api-test-{tag}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).expect("create temp dir");
            TempDir(dir)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// AN12196 Table 28: key-0 session in which GetCardUID returns 04958CAA5C5E80.
    fn an12196_key0_session() -> ActiveSession {
        let k = |s: &str| -> [u8; 16] { hex::decode(s).unwrap().try_into().unwrap() };
        ActiveSession {
            session: Session::from_parts(
                k("2B4D963C014DC36F24F69A50A394F875"),
                k("379D32130CE61705DD5FD8C36B95D764"),
                [0xDF, 0x05, 0x55, 0x22],
                0,
                0,
            ),
            generation: 1,
        }
    }
    const AN12196_GET_CARD_UID: (&str, &str) = (
        "90510000088E2C155ADDA99BE300",
        "70756055688505B52A5E26E59E329CD6595F672298EA41B79100",
    );
    const AN12196_UID: &str = "04958CAA5C5E80";

    fn fake_session(key_no: u8) -> ActiveSession {
        ActiveSession {
            session: Session::from_parts([1; 16], [2; 16], [0xAA, 0xBB, 0xCC, 0xDD], 5, key_no),
            generation: 1,
        }
    }

    const SELECT_APP: (&str, &str) = ("00A4040007D276000085010100", "9000");

    #[test]
    fn key_ref_deserialises_all_kinds() {
        let k: KeyRef = serde_json::from_str(r#"{"kind":"default"}"#).unwrap();
        assert!(matches!(k, KeyRef::Default));
        let k: KeyRef =
            serde_json::from_str(r#"{"kind":"hex","hex":"00112233445566778899AABBCCDDEEFF"}"#)
                .unwrap();
        assert!(matches!(k, KeyRef::Hex { .. }));
        let k: KeyRef =
            serde_json::from_str(r#"{"kind":"vault","uid":"04AB374AB41790","keyNo":2}"#).unwrap();
        assert!(matches!(k, KeyRef::Vault { key_no: 2, .. }));
    }

    #[test]
    fn change_key_request_deserialises_from_ui_shape() {
        let json = r#"{"keyNo":1,"newKey":{"kind":"random"},"oldKey":{"kind":"default"},
            "newKeyVersion":1,"masterKey":null,"note":"test"}"#;
        let r: ChangeKeyRequest = serde_json::from_str(json).unwrap();
        assert_eq!(r.key_no, 1);
        assert!(matches!(r.new_key, NewKeySource::Random));
        assert!(r.master_key.is_none());
    }

    #[test]
    fn ui_types_serialise_in_camel_case() {
        let v = serde_json::to_value(RawApduResult {
            data: "AB".into(),
            sw: 0x9000,
            session_dropped: true,
        })
        .unwrap();
        assert_eq!(v["sessionDropped"], true);
        let v = serde_json::to_value(fake_session(0).info()).unwrap();
        assert_eq!(v["ti"], "AABBCCDD");
        assert_eq!(v["cmdCtr"], 5);
        assert_eq!(v["keyNo"], 0);
    }

    #[test]
    fn key_hex_parsing_and_errors_hide_input() {
        let k = parse_key_hex("00112233 44556677 8899AABB CCDDEEFF").unwrap();
        assert_eq!(k[15], 0xFF);
        let e = parse_key_hex("DEADBEEF").unwrap_err();
        assert!(matches!(e, AppError::Input(_)));
        assert!(!e.to_string().contains("DEADBEEF"));
        assert!(parse_key_hex(&"G".repeat(32)).is_err());
    }

    #[test]
    fn argument_ranges() {
        assert_eq!(key_no_arg(4).unwrap(), 4);
        assert!(key_no_arg(5).is_err());
        assert_eq!(file_no_arg(31).unwrap(), 31);
        assert!(file_no_arg(32).is_err());
        assert!(byte_arg(256, "x").is_err());
        assert!(parse_hex("ABC", "x").is_err());
        assert_eq!(parse_hex("ab cd", "x").unwrap(), vec![0xAB, 0xCD]);
        assert_eq!(ascii_preview(b"Hi\x00\x7F~"), "Hi..~");
    }

    #[test]
    fn comm_mode_follows_datasheet_free_access_rule() {
        use CommMode::*;
        // No session: always plain.
        assert_eq!(file_access_mode(Full, None, &[2, 0]), Plain);
        // Keyed access with the session key: the file's mode.
        assert_eq!(file_access_mode(Full, Some(2), &[2, 0]), Full);
        // Only free access satisfied under a session: plain.
        assert_eq!(file_access_mode(Full, Some(1), &[ACCESS_FREE, 0]), Plain);
        // Nothing satisfied: the file's mode (the card will refuse).
        assert_eq!(file_access_mode(Mac, Some(1), &[2, 3]), Mac);
    }

    #[test]
    fn failed_ctr_encoding() {
        assert_eq!(
            failed_ctr_data(true, 1000, 10).unwrap(),
            [1, 0xE8, 0x03, 0x0A, 0x00]
        );
        assert!(failed_ctr_data(true, 0, 10).is_err());
        assert!(failed_ctr_data(true, 70000, 10).is_err());
        // Disabling ignores limit and decrement: factory values are sent.
        assert_eq!(
            failed_ctr_data(false, 0, 99_999).unwrap(),
            [0, 0xE8, 0x03, 0x0A, 0x00]
        );
    }

    /// Review finding: a one-shot limit or a zero decrement can block key 0
    /// for good, so it needs the KEY LOCKOUT RISK phrase.
    #[test]
    fn risky_failed_ctr_configurations() {
        let risky = |e, l, d| failed_ctr_is_risky(&failed_ctr_data(e, l, d).unwrap());
        assert!(risky(true, 1, 0));
        assert!(risky(true, 9, 10));
        assert!(risky(true, 1000, 0));
        assert!(!risky(true, 10, 1));
        assert!(!risky(true, 1000, 10));
        assert!(!risky(false, 1, 0));
    }

    #[test]
    fn raw_apdu_risky_commands_need_phrase() {
        for ins in RAW_RISKY_COMMANDS {
            let apdu = [0x90, ins, 0x00, 0x00, 0x00];
            let e = check_raw_apdu(&apdu, None).unwrap_err();
            assert!(matches!(e, AppError::ConfirmationRequired(_)));
            assert!(check_raw_apdu(&apdu, Some("raw risk")).is_err());
            assert!(check_raw_apdu(&apdu, Some(CONFIRM_RAW_RISK)).is_ok());
        }
        assert!(check_raw_apdu(&[0x90, 0x60, 0x00, 0x00, 0x00], None).is_ok());
        assert!(check_raw_apdu(&[0x00, 0xA4, 0x04], None).is_err());
    }

    #[test]
    fn raw_apdu_drops_session_and_reports_it() {
        // Without the phrase nothing is sent and the session is kept.
        let (r, s, _) = run_mock(&[], Some(fake_session(0)), |c| {
            op_apdu_raw(c, &[0x90, 0xC4, 0x00, 0x00, 0x00], None)
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(s.is_some());

        let (r, s, t) = run_mock(
            &[("9060000000", "0401013300160591AF")],
            Some(fake_session(0)),
            |c| op_apdu_raw(c, &[0x90, 0x60, 0x00, 0x00, 0x00], None),
        );
        let r = r.unwrap();
        assert!(r.session_dropped);
        assert_eq!(r.sw, 0x91AF);
        assert_eq!(r.data, "04010133001605");
        assert!(s.is_none());
        assert!(t.script.is_empty());
    }

    fn sdm_lock_input(change: u8) -> FileSettingsInput {
        FileSettingsInput {
            comm_mode: CommMode::Plain,
            access: model::AccessRights {
                read: 0xE,
                write: 0,
                read_write: 0,
                change,
            },
            sdm_enabled: false,
            sdm: None,
        }
    }

    #[test]
    fn lock_forever_is_enforced_before_any_apdu() {
        // An empty script: any transmit would panic.
        let (r, s, _) = run_mock(&[], Some(fake_session(0)), |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(0xF), None)
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(s.is_some(), "a refused confirmation keeps the session");
        let (r, _, _) = run_mock(&[], None, |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(0xF), Some("lock forever"))
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
    }

    #[test]
    fn free_change_access_needs_its_phrase_before_any_apdu() {
        let (r, s, _) = run_mock(&[], Some(fake_session(0)), |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(ACCESS_FREE), None)
        });
        match r {
            Err(AppError::ConfirmationRequired(m)) => assert!(m.contains(CONFIRM_FREE_CHANGE)),
            other => panic!("unexpected {other:?}"),
        }
        assert!(s.is_some());
        let (r, _, _) = run_mock(&[], None, |c| {
            op_file_change_settings(
                c,
                2,
                &sdm_lock_input(ACCESS_FREE),
                Some(CONFIRM_LOCK_FOREVER),
            )
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(
            check_settings_phrases(&sdm_lock_input(ACCESS_FREE), Some(CONFIRM_FREE_CHANGE)).is_ok()
        );
        assert!(check_settings_phrases(&sdm_lock_input(0), None).is_ok());
    }

    /// Review finding: once ChangeFileSettings is accepted, a failed read-back
    /// must say that the new settings are active.
    #[test]
    fn change_settings_read_back_failure_says_settings_were_applied() {
        let (r, _, t) = run_mock(
            &[
                SELECT_APP,
                ("90F50000010200", "0000E0EE0001009100"),
                ("905F000004020000E000", "9100"),
                // The tag leaves the field: no response to the read-back.
                ("00A4040007D276000085010100", ""),
            ],
            None,
            |c| op_file_change_settings(c, 2, &sdm_lock_input(0), None),
        );
        let e = r.unwrap_err();
        assert!(e.to_string().contains("was accepted"), "{e}");
        assert!(t.script.is_empty());
    }

    #[test]
    fn change_file_settings_plain_without_session() {
        // File 02: Plain, Read E, Write E, ReadWrite E, Change 0, 256 bytes.
        let (r, s, t) = run_mock(
            &[
                SELECT_APP,
                ("90F50000010200", "0000E0EE0001009100"),
                // Read E, Write 0, ReadWrite 0, Change 0 -> AccessRights 00 E0.
                ("905F000004020000E000", "9100"),
                SELECT_APP,
                ("90F50000010200", "000000E00001009100"),
            ],
            None,
            |c| op_file_change_settings(c, 2, &sdm_lock_input(0), None),
        );
        let fs = r.unwrap();
        assert_eq!(fs.access.read, 0xE);
        assert_eq!(fs.access.write, 0);
        assert!(s.is_none());
        assert!(t.script.is_empty());
    }

    #[test]
    fn file_read_plain_without_session_uses_settings_size() {
        let (r, s, t) = run_mock(
            &[
                SELECT_APP,
                ("90F50000010200", "0000E0EE0400009100"),
                ("90AD0000070200000004000000", "D10100559100"),
            ],
            None,
            |c| op_file_read(c, 2, 0, 0, None),
        );
        let fd = r.unwrap();
        assert_eq!(fd.data, "D1010055");
        assert_eq!(fd.ascii, "...U");
        assert_eq!(fd.comm_mode_used, CommMode::Plain);
        assert!(s.is_none());
        assert!(t.script.is_empty());
    }

    #[test]
    fn ndef_read_policy() {
        let fs = |sdm: bool, read: u8| FileSettings {
            file_no: 2,
            file_type: 0,
            comm_mode: CommMode::Plain,
            access: model::AccessRights {
                read,
                write: 0,
                read_write: 0,
                change: 0,
            },
            size: 256,
            sdm_enabled: sdm,
            sdm: None,
            raw: String::new(),
        };
        assert!(ndef_read_needs_unauthenticated(
            &fs(true, ACCESS_FREE),
            true
        ));
        assert!(!ndef_read_needs_unauthenticated(
            &fs(true, ACCESS_FREE),
            false
        ));
        assert!(!ndef_read_needs_unauthenticated(
            &fs(false, ACCESS_FREE),
            true
        ));
        // A keyed read: a phone cannot read it anyway, keep the session.
        assert!(!ndef_read_needs_unauthenticated(&fs(true, 1), true));
    }

    /// Review finding: inside a session the tag returns the static template,
    /// so ndef_read on an SDM file ends the session and reads like a phone.
    #[test]
    fn ndef_read_on_sdm_file_drops_the_session_and_reads_plain() {
        let k = |s: &str| -> [u8; 16] { hex::decode(s).unwrap().try_into().unwrap() };
        // AN12196 Table 7: GetFileSettings in MAC mode (SDM on, read E, 256 bytes).
        let session = ActiveSession {
            session: Session::from_parts(
                [0u8; 16],
                k("8248134A386E86EB7FAF54A52E536CB6"),
                [0x7A, 0x21, 0x08, 0x5E],
                0,
                0,
            ),
            generation: 1,
        };
        let mut file = "0000".to_string();
        file.push_str(&"00".repeat(254));
        file.push_str("9100");
        let (r, s, t) = run_mock(
            &[
                (
                    "90F5000009026597A457C8CD442C00",
                    "0040EEEE000100D1FE001F00004400004400002000006A00002A474282E7A479869100",
                ),
                SELECT_APP,
                ("90AD0000070200000000010000", file.as_str()),
            ],
            Some(session),
            op_ndef_read,
        );
        let r = r.unwrap();
        assert!(r.session_dropped);
        assert_eq!(r.info.nlen, 0);
        assert!(s.is_none());
        assert!(t.script.is_empty());
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["sessionDropped"], true);
        assert_eq!(v["nlen"], 0);
    }

    #[test]
    fn vault_key_ref_accepts_a_record_id() {
        let k: KeyRef = serde_json::from_str(
            r#"{"kind":"vault","uid":"04AB374AB41790","keyNo":0,"id":"0011223344556677"}"#,
        )
        .unwrap();
        assert!(matches!(k, KeyRef::Vault { id: Some(ref i), .. } if i == "0011223344556677"));
    }

    /// Review finding: ChangeKey reached the tag but the response was lost.
    /// The new key stays pending; it must stay reachable (by id) and
    /// promotable even though an older active key exists.
    #[test]
    fn lost_change_key_response_keeps_the_new_key_reachable() {
        const OLD: &str = "A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0A0";
        const NEW: [u8; 16] = [0xB1; 16];
        let dir = TempDir::new("lost-changekey");
        let mut v = Vault::new_for_tests();
        v.create(&dir.0.join("v.json"), "correct horse battery")
            .unwrap();
        v.put_key(AN12196_UID, 1, OLD, 0, KeyStatus::Active, None)
            .unwrap();
        let vault = Mutex::new(v);
        let plan = KeyChangePlan {
            key_no: 1,
            version: 1,
            new_key: Zeroizing::new(NEW),
            old_key: Some(Zeroizing::new([0xA0; 16])),
            master_key: None,
            save_to_vault: true,
            note: None,
        };
        let mut t = MockTransport::new(&[AN12196_GET_CARD_UID]);
        t.strict = false;
        // ChangeKey: the command reaches the tag, the answer is lost.
        t.script.push_back((vec![], vec![]));
        let (r, s, t) = run_mock_with(t, Some(an12196_key0_session()), &vault, |c| {
            op_key_change(c, &plan)
        });
        let e = r.unwrap_err();
        assert!(e.to_string().contains("pending"), "{e}");
        assert!(s.is_none());
        assert!(t.script.is_empty());

        let mut v = lock(&vault);
        let entry = v.entry(AN12196_UID).unwrap().unwrap();
        let st: Vec<_> = entry.keys.iter().map(|k| k.status).collect();
        assert_eq!(st, [KeyStatus::Active, KeyStatus::Pending]);
        let pending = entry.keys[1].id.clone();
        // The new key is reachable by id and can be promoted.
        assert_eq!(
            *v.reveal_key_bytes(AN12196_UID, 1, Some(&pending)).unwrap(),
            NEW
        );
        v.set_key_status(AN12196_UID, 1, &pending, KeyStatus::Active)
            .unwrap();
        assert_eq!(*v.reveal_key_bytes(AN12196_UID, 1, None).unwrap(), NEW);
    }

    #[test]
    fn card_error_with_session_drops_it() {
        let (r, s, _) = run_mock(&[], Some(fake_session(0)), |_c| -> AppResult<()> {
            Err(AppError::card(0x919D, "Permission denied"))
        });
        assert!(r.is_err());
        assert!(s.is_none());
        let (_, s, _) = run_mock(&[], Some(fake_session(0)), |_c| -> AppResult<()> {
            Err(AppError::input("bad"))
        });
        assert!(s.is_some(), "input errors keep the session");
    }

    #[test]
    fn set_configuration_requires_key0_session() {
        let (r, _, _) = run_mock(&[], None, |c| {
            op_set_configuration(c, SET_CONFIG_PICC, &[2], "Enabling Random ID")
        });
        assert!(matches!(r, Err(AppError::Input(_))));
        let (r, s, _) = run_mock(&[], Some(fake_session(2)), |c| {
            op_set_configuration(c, SET_CONFIG_PICC, &[2], "Enabling Random ID")
        });
        assert!(matches!(r, Err(AppError::Input(_))));
        assert!(s.is_some());
    }

    #[test]
    fn backup_rule() {
        let random = NewKeySource::Random;
        let hex = NewKeySource::Hex {
            hex: "00".repeat(16),
        };
        assert!(check_backup_rule(true, &random, None).is_ok());
        assert!(matches!(
            check_backup_rule(false, &hex, None),
            Err(AppError::ConfirmationRequired(_))
        ));
        assert!(check_backup_rule(false, &hex, Some(CONFIRM_NO_BACKUP)).is_ok());
        assert!(matches!(
            check_backup_rule(false, &random, Some(CONFIRM_NO_BACKUP)),
            Err(AppError::Input(_))
        ));
    }

    #[test]
    fn key_change_needs_key0_session_and_sends_nothing_otherwise() {
        let plan = KeyChangePlan {
            key_no: 1,
            version: 1,
            new_key: Zeroizing::new([7; 16]),
            old_key: Some(Zeroizing::new([0; 16])),
            master_key: None,
            save_to_vault: false,
            note: None,
        };
        let (r, _, _) = run_mock(&[], None, |c| op_key_change(c, &plan));
        assert!(matches!(r, Err(AppError::Input(_))));
        let (r, s, _) = run_mock(&[], Some(fake_session(3)), |c| op_key_change(c, &plan));
        assert!(matches!(r, Err(AppError::Input(_))));
        assert!(s.is_some());
    }

    #[test]
    fn annotate_keeps_kind_and_sw() {
        let e = annotate(
            AppError::card(0x911E, "Integrity error"),
            "Kept as pending.",
        );
        match e {
            AppError::Card { sw, message } => {
                assert_eq!(sw, 0x911E);
                assert!(message.ends_with("Kept as pending."));
            }
            _ => panic!("kind changed"),
        }
    }
}
