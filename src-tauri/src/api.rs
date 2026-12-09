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
//! Architecture rule 3: a command with an irreversible or risky effect is
//! refused before any APDU is sent unless the caller explicitly allows that
//! effect ([`Ack`]). How a person confirms it (a typed phrase, a checkbox) is
//! the UI's job; this check only makes sure no call path does it by default.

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
    self, ACCESS_FREE, ACCESS_NEVER, CommMode, CryptoMode, FileSettings, FileSettingsInput,
    TtStatus, VersionInfo,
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

/// An irreversible or risky effect a command may only have when the caller
/// lists it in `allow` (architecture rule 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ack {
    /// `file_change_settings`: Change access becomes Never (F), settings frozen.
    LockForever,
    /// `file_change_settings`: Change access becomes Free (E).
    FreeChange,
    /// `config_failed_ctr`: a configuration that can block key 0 for good
    /// (see [`failed_ctr_is_risky`]).
    KeyLockout,
    /// `config_set_random_id`: irreversible.
    RandomId,
    /// `config_enable_lrp`: irreversible.
    Lrp,
    /// `key_change` while the vault is locked: the new key is not backed up.
    NoBackup,
    /// `apdu_raw` with native ChangeKey, ChangeFileSettings or SetConfiguration.
    RawRisk,
    /// `config_set` option 04h bit 2: chained WriteData in MAC/Full mode off, for good.
    ChainedWriteOff,
    /// `config_tag_tamper` / `config_set` option 07h bit 0: Tag Tamper on, for good.
    TagTamper,
}
/// A failed-auth limit below this, with the counter enabled, needs [`Ack::KeyLockout`].
const FAILED_CTR_SAFE_LIMIT: u16 = 10;
/// Native commands that `apdu_raw` only sends with [`Ack::RawRisk`].
const RAW_RISKY_COMMANDS: [u8; 3] = [
    cmd::CHANGE_KEY,
    cmd::CHANGE_FILE_SETTINGS,
    cmd::SET_CONFIGURATION,
];

/// SetConfiguration option: PICC configuration (Random ID).
const SET_CONFIG_PICC: u8 = 0x00;
/// SetConfiguration option: capability data (LRP).
const SET_CONFIG_CAPABILITIES: u8 = 0x05;
/// SetConfiguration option: Tag Tamper configuration (NT4H2421Tx Table 50).
const SET_CONFIG_TAG_TAMPER: u8 = 0x07;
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
    /// The generated key, only for a random key not saved to a vault (shown once).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_key_hex: Option<String>,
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
    /// Secure-messaging mode of the session.
    pub mode: CryptoMode,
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
    /// Secure-messaging mode, when an authentication on this connection told it.
    pub crypto_mode: Option<CryptoMode>,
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
    /// SDM crypto mode of the tag (default AES).
    #[serde(default)]
    pub mode: CryptoMode,
    /// The NDEF file as read from the tag (hex): offsets come from it instead
    /// of a file rebuilt from `url`.
    #[serde(default)]
    pub file_hex: Option<String>,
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
            mode: self.session.mode(),
        }
    }
}

/// State shared by all commands (managed by Tauri).
pub struct AppState {
    reader: Mutex<ReaderManager>,
    session: Mutex<Option<ActiveSession>>,
    /// Crypto mode learned for the tag of a card generation (auth or LRP enable).
    tag_mode: Mutex<Option<(u64, CryptoMode)>>,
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
            tag_mode: Mutex::new(None),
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
        let mut tag_mode = lock(&self.tag_mode);
        let mut card = Card {
            t: &mut transport,
            session: &mut session,
            tag_mode: &mut tag_mode,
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
    tag_mode: &'a mut Option<(u64, CryptoMode)>,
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

    /// Crypto mode learned for the tag on this connection.
    fn known_mode(&self) -> Option<CryptoMode> {
        self.tag_mode
            .filter(|(g, _)| *g == self.generation)
            .map(|(_, m)| m)
    }

    fn set_known_mode(&mut self, mode: CryptoMode) {
        *self.tag_mode = Some((self.generation, mode));
    }

    /// [`Self::authenticate_mode`] in the mode known for the tag.
    fn authenticate(&mut self, key_no: u8, key: &Key16) -> AppResult<SessionInfo> {
        self.authenticate_mode(key_no, key, None)
    }

    /// Selects the NDEF application and runs `AuthenticateEV2First` or
    /// `AuthenticateLRPFirst`; the new session replaces the current one (which
    /// is dropped first). Without `mode`: the known mode, else AES, retried in
    /// LRP when the tag answers PERMISSION_DENIED (datasheet Table 19).
    fn authenticate_mode(
        &mut self,
        key_no: u8,
        key: &Key16,
        mode: Option<CryptoMode>,
    ) -> AppResult<SessionInfo> {
        *self.session = None;
        self.label("ISOSelectFile NDEF application");
        commands::select_ndef_app(&mut *self.t)?;
        let first = mode.or(self.known_mode()).unwrap_or_default();
        let s = match self.auth_first(key_no, key, first) {
            Err(AppError::Card { sw, .. })
                if mode.is_none() && first == CryptoMode::Aes && sw == session::SW_LRP_EXPECTED =>
            {
                self.auth_first(key_no, key, CryptoMode::Lrp)?
            }
            r => r?,
        };
        self.set_known_mode(s.mode());
        self.set_session(s);
        self.session
            .as_ref()
            .map(ActiveSession::info)
            .ok_or_else(|| AppError::protocol("Session missing after authentication"))
    }

    fn auth_first(&mut self, key_no: u8, key: &Key16, mode: CryptoMode) -> AppResult<Session> {
        let name = match mode {
            CryptoMode::Aes => "AuthenticateEV2First",
            CryptoMode::Lrp => "AuthenticateLRPFirst",
        };
        self.label(&format!("{name} key {key_no}"));
        session::authenticate_first(&mut *self.t, key_no, key, mode)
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

/// Fails with [`AppError::ConfirmationRequired`] unless `allow` lists `ack`.
fn require_ack(allow: &[Ack], ack: Ack, what: &str) -> AppResult<()> {
    if allow.contains(&ack) {
        Ok(())
    } else {
        Err(AppError::ConfirmationRequired(format!(
            "{what} Not confirmed: nothing was sent."
        )))
    }
}

/// The effects `file_change_settings` needs allowed (architecture rule 3).
fn check_settings_acks(input: &FileSettingsInput, allow: &[Ack]) -> AppResult<()> {
    if model::is_irreversible(input) {
        require_ack(
            allow,
            Ack::LockForever,
            "Setting the Change access condition to Never (F) makes these file settings permanent.",
        )?;
    }
    if model::opens_change_access(input) {
        require_ack(
            allow,
            Ack::FreeChange,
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

/// Checks the raw APDU rules: size, and [`Ack::RawRisk`] for native
/// commands that can permanently change the tag.
fn check_raw_apdu(apdu: &[u8], allow: &[Ack]) -> AppResult<()> {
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
        require_ack(
            allow,
            Ack::RawRisk,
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
    // Reader pseudo-APDUs do not reach the tag: the session survives them.
    let uid = reader_get_data(card, 0x00, "GET DATA (UID)")?;
    let ats = reader_get_data(card, 0x01, "GET DATA (ATS)")?;
    // In a session the application is selected already (selecting it again
    // would end the session); GetVersion then runs in MAC mode.
    let ndef_app_selected = if card.session.is_some() {
        true
    } else {
        card.label("ISOSelectFile NDEF application");
        match commands::select_ndef_app(&mut *card.t) {
            Ok(()) => true,
            Err(AppError::Card { .. }) => false,
            Err(e) => return Err(e),
        }
    };
    card.label("GetVersion");
    let (t, s) = card.parts();
    let raw = commands::get_version(t, s)?;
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
        crypto_mode: card.known_mode(),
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
        // Random ID: the signature may still be readable, but it signs the
        // real UID, which only an authenticated GetCardUID gives.
        card.label("Read_Sig");
        let signature = match commands::read_sig(&mut *card.t, None) {
            Ok(sig) => Some(hex::encode_upper(sig)),
            Err(AppError::Card { .. }) => None,
            Err(e) => return Err(e),
        };
        let message = if signature.is_some() {
            "Random ID is enabled: signature read but not verified (it signs the real UID). Authenticate first to verify it."
        } else {
            "Random ID is enabled: authenticate first to read the real UID and the signature."
        };
        return Ok(OriginalityResult {
            uid: hex::encode_upper(&uid),
            signature,
            valid: None,
            message: message.into(),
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
    allow: &[Ack],
) -> AppResult<FileSettings> {
    check_settings_acks(input, allow)?;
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

fn op_ndef_read(card: &mut Card<'_>, keep_session: bool) -> AppResult<NdefReadInfo> {
    let fs = card.get_file_settings(NDEF_FILE_NO)?;
    let session_dropped =
        !keep_session && ndef_read_needs_unauthenticated(&fs, card.session.is_some());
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
    /// Whether the new key was generated here.
    random: bool,
    /// Whether to prove the new key by authenticating with it afterwards.
    verify: bool,
    note: Option<String>,
}

/// Checks the key-change request and the vault/backup rules before anything
/// is sent, and resolves the keys.
fn plan_key_change(
    state: &AppState,
    req: &ChangeKeyRequest,
    allow: &[Ack],
    verify: bool,
) -> AppResult<KeyChangePlan> {
    let key_no = key_no_arg(req.key_no)?;
    let version = byte_arg(req.new_key_version, "Key version")?;
    if key_no != 0 && req.old_key.is_none() {
        return Err(AppError::input(format!(
            "The current value of key {key_no} is required to change it"
        )));
    }
    let save_to_vault = lock(&state.vault).is_unlocked();
    check_backup_rule(save_to_vault, allow)?;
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
        random: matches!(req.new_key, NewKeySource::Random),
        verify,
        note: req.note.clone(),
    })
}

/// Rule 4 and [`Ack::NoBackup`]: without an unlocked vault the caller must
/// allow it (a random key is then returned once in the result).
fn check_backup_rule(vault_unlocked: bool, allow: &[Ack]) -> AppResult<()> {
    if vault_unlocked {
        return Ok(());
    }
    require_ack(
        allow,
        Ack::NoBackup,
        "The vault is locked, so the new key cannot be backed up before it is written.",
    )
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

    // 5. Prove the new key by authenticating with it (unless told not to).
    let verified = plan.verify && card.authenticate(key_no, &plan.new_key).is_ok();
    if plan.verify && !verified {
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
    let mut message = match (verified || !plan.verify, plan.save_to_vault) {
        (true, saved) if !plan.verify => format!(
            "Key {key_no} changed (version {}); the tag accepted it, not verified by authenticating.{}",
            plan.version,
            if saved {
                " The vault entry is now active."
            } else {
                " The key was NOT saved to a vault."
            }
        ),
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
    let accepted = verified || !plan.verify;
    let mut still_pending = !accepted;
    if accepted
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
        new_key_hex: (plan.random && !plan.save_to_vault).then(|| new_hex.to_string()),
        message,
    })
}

fn op_apdu_raw(card: &mut Card<'_>, apdu: &[u8], allow: &[Ack]) -> AppResult<RawApduResult> {
    check_raw_apdu(apdu, allow)?;
    // Reader pseudo-APDUs (CLA FF) never reach the tag.
    let session_dropped = apdu[0] != 0xFF && card.session.take().is_some();
    card.label("Raw APDU");
    let r = card.t.transmit(apdu)?;
    Ok(RawApduResult {
        data: hex::encode_upper(&r.data),
        sw: r.sw(),
        session_dropped,
    })
}

/// `AuthenticateFirst` sending `cap` as PCDCap2 (see [`Card::authenticate_mode`]).
fn op_auth_with_cap(
    card: &mut Card<'_>,
    key_no: u8,
    key: &Key16,
    mode: Option<CryptoMode>,
    cap: &[u8],
) -> AppResult<SessionInfo> {
    *card.session = None;
    card.label("ISOSelectFile NDEF application");
    commands::select_ndef_app(&mut *card.t)?;
    let mode = mode.or(card.known_mode()).unwrap_or_default();
    card.label(&format!(
        "AuthenticateFirst key {key_no} PCDCap2 {}",
        hex::encode_upper(cap)
    ));
    let s = session::authenticate_first_with_cap(&mut *card.t, key_no, key, mode, cap)?;
    card.set_known_mode(s.mode());
    card.set_session(s);
    card.session
        .as_ref()
        .map(ActiveSession::info)
        .ok_or_else(|| AppError::protocol("Session missing after authentication"))
}

/// `AuthenticateEV2NonFirst` / `AuthenticateLRPNonFirst` inside the session.
fn op_auth_non_first(card: &mut Card<'_>, key_no: u8, key: &Key16) -> AppResult<SessionInfo> {
    card.label(&format!("AuthenticateNonFirst key {key_no}"));
    let (t, s) = card.require_session("Non-first authentication")?;
    session::authenticate_non_first(t, s, key_no, key)?;
    card.session
        .as_ref()
        .map(ActiveSession::info)
        .ok_or_else(|| AppError::protocol("Session missing after authentication"))
}

/// One native command with the session's secure messaging (AES or LRP).
fn op_native_in_session(
    card: &mut Card<'_>,
    code: u8,
    header: &[u8],
    data: &[u8],
    mode: CommMode,
) -> AppResult<RawApduResult> {
    card.label(&format!("Native {code:02X} in session ({mode:?})"));
    let key_no = card.session_key_no();
    let (t, s) = card.require_session("A native command in session")?;
    if code == cmd::CHANGE_KEY && mode == CommMode::Full && header.first().copied() == key_no {
        // ChangeKey of the authenticated key ends the session (no response MAC).
        session::command_full_session_ending(t, s, code, header, data)?;
        *card.session = None;
        return Ok(RawApduResult {
            data: String::new(),
            sw: 0x9100,
            session_dropped: true,
        });
    }
    let r = session::command(t, Some(s), mode, code, header, data)?;
    Ok(RawApduResult {
        data: hex::encode_upper(&r),
        sw: 0x9100,
        session_dropped: false,
    })
}

/// Whether option `05` data sets PDCap2.1 bit 1 (LRP).
fn config_sets_lrp(option: u8, data: &[u8]) -> bool {
    option == SET_CONFIG_CAPABILITIES && data.get(4).is_some_and(|b| b & 0x02 != 0)
}

/// The Acks a generic SetConfiguration needs (same rules as the specific commands).
fn check_config_acks(option: u8, data: &[u8], allow: &[Ack], lrp_known: bool) -> AppResult<()> {
    if option == SET_CONFIG_PICC && data.first().is_some_and(|b| b & 0x02 != 0) {
        require_ack(
            allow,
            Ack::RandomId,
            "Random ID cannot be disabled once enabled.",
        )?;
    }
    if config_sets_lrp(option, data) && !lrp_known {
        require_ack(allow, Ack::Lrp, "LRP mode cannot be disabled.")?;
    }
    if option == 0x04 && data.first().is_some_and(|b| b & 0x04 != 0) {
        require_ack(
            allow,
            Ack::ChainedWriteOff,
            "Chained WriteData in MAC/Full mode cannot be enabled again.",
        )?;
    }
    if option == SET_CONFIG_TAG_TAMPER && data.first().is_some_and(|b| b & 0x01 != 0) {
        require_ack(allow, Ack::TagTamper, TT_PERMANENT)?;
    }
    if option == SET_CONFIG_FAILED_CTR
        && let Ok(d) = <[u8; 5]>::try_from(data)
        && failed_ctr_is_risky(&d)
    {
        require_ack(
            allow,
            Ack::KeyLockout,
            "With this limit or decrement a few failed authentications can block key 0 permanently.",
        )?;
    }
    Ok(())
}

/// The Acks raw ChangeFileSettings data needs, decided from its AccessRights.
fn check_raw_settings_acks(data: &[u8], allow: &[Ack]) -> AppResult<()> {
    let Some(&ar0) = data.get(1).filter(|_| data.len() >= 3) else {
        return Err(AppError::input(
            "ChangeFileSettings data needs at least FileOption and AccessRights (3 bytes)",
        ));
    };
    match ar0 & 0x0F {
        ACCESS_NEVER => require_ack(
            allow,
            Ack::LockForever,
            "Setting the Change access condition to Never (F) makes these file settings permanent.",
        ),
        ACCESS_FREE => require_ack(
            allow,
            Ack::FreeChange,
            "With Change access Free (E) anyone can change these file settings without a key.",
        ),
        _ => Ok(()),
    }
}

/// ChangeFileSettings with caller-built data; `mode` None = as `file_change_settings`.
fn op_file_change_settings_raw(
    card: &mut Card<'_>,
    file_no: u8,
    data: &[u8],
    mode: Option<CommMode>,
    allow: &[Ack],
) -> AppResult<FileSettings> {
    check_raw_settings_acks(data, allow)?;
    let mode = match mode {
        Some(m) => {
            card.prepare()?;
            m
        }
        None => {
            let current = card.get_file_settings(file_no)?;
            match card.session_key_no() {
                None => CommMode::Plain,
                Some(k) if k == current.access.change => CommMode::Full,
                Some(_) if current.access.change == ACCESS_FREE => CommMode::Plain,
                Some(_) => CommMode::Full,
            }
        }
    };
    card.label("ChangeFileSettings (raw)");
    let (t, s) = card.parts();
    session::command(t, s, mode, cmd::CHANGE_FILE_SETTINGS, &[file_no], data)?;
    card.get_file_settings(file_no).map_err(|e| {
        annotate(
            e,
            "ChangeFileSettings was accepted by the tag; only re-reading the settings failed.",
        )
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

/// `AuthenticateEV2First` / `AuthenticateLRPFirst` with `key` in slot
/// `key_no`; `mode` null = the known mode, else AES with LRP retry.
/// `non_first`: AuthenticateEV2NonFirst / LRPNonFirst inside the session.
/// `pcd_cap2`: PCDCap2 bytes (hex, 0..6) sent instead of the default.
#[tauri::command]
pub async fn auth(
    app: AppHandle,
    key_no: u32,
    key: KeyRef,
    mode: Option<CryptoMode>,
    non_first: Option<bool>,
    pcd_cap2: Option<String>,
) -> AppResult<SessionInfo> {
    blocking(app, move |st| {
        let key_no = key_no_arg(key_no)?;
        let key = st.resolve_key(&key)?;
        let cap = pcd_cap2
            .as_deref()
            .filter(|h| !h.trim().is_empty())
            .map(|h| parse_hex(h, "PCDCap2"))
            .transpose()?;
        if non_first.unwrap_or(false) {
            return st.with_card(|card| op_auth_non_first(card, key_no, &key));
        }
        match cap {
            Some(cap) => st.with_card(|card| op_auth_with_cap(card, key_no, &key, mode, &cap)),
            None => st.with_card(|card| card.authenticate_mode(key_no, &key, mode)),
        }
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

/// `ChangeFileSettings`; `allow` must list [`Ack::LockForever`] when Change
/// becomes `F` and [`Ack::FreeChange`] when it becomes `E`.
/// Returns the settings read back from the tag.
#[tauri::command]
pub async fn file_change_settings(
    app: AppHandle,
    file_no: u32,
    input: FileSettingsInput,
    allow: Option<Vec<Ack>>,
) -> AppResult<FileSettings> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        // Checked here too, so a missing permission never even touches the reader.
        check_settings_acks(&input, &allow)?;
        st.with_card(|card| op_file_change_settings(card, file_no, &input, &allow))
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
/// applies mirroring (`sessionDropped` tells the UI). `keep_session` reads
/// inside the session instead (the tag then returns the static template).
#[tauri::command]
pub async fn ndef_read(app: AppHandle, keep_session: Option<bool>) -> AppResult<NdefReadInfo> {
    let keep = keep_session.unwrap_or(false);
    blocking(app, move |st| st.with_card(|card| op_ndef_read(card, keep))).await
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

/// The save-first key change (see architecture rule 4). `verify` false skips
/// the authentication with the new key (the session stays as ChangeKey left it).
#[tauri::command]
pub async fn key_change(
    app: AppHandle,
    req: ChangeKeyRequest,
    allow: Option<Vec<Ack>>,
    verify: Option<bool>,
) -> AppResult<ChangeKeyResult> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let plan = plan_key_change(st, &req, &allow, verify.unwrap_or(true))?;
        st.with_card(|card| op_key_change(card, &plan))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: configuration
// ---------------------------------------------------------------------------

/// Enables Random ID (irreversible; needs [`Ack::RandomId`] and key 0).
#[tauri::command]
pub async fn config_set_random_id(app: AppHandle, allow: Option<Vec<Ack>>) -> AppResult<()> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        require_ack(
            &allow,
            Ack::RandomId,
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

/// Switches the tag to LRP mode (irreversible; needs [`Ack::Lrp`] and key 0).
/// The session is dropped afterwards; the tag is then known to be in LRP mode.
#[tauri::command]
pub async fn config_enable_lrp(app: AppHandle, allow: Option<Vec<Ack>>) -> AppResult<()> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        require_ack(&allow, Ack::Lrp, "LRP mode cannot be disabled.")?;
        st.with_card(|card| {
            card.label("SetConfiguration LRP");
            // PDCap2: 4 bytes RFU, PDCap2.1 bit 1 = enable LRP, 3 bytes RFU, PDCap2.5, PDCap2.6.
            let data = [0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00];
            op_set_configuration(card, SET_CONFIG_CAPABILITIES, &data, "Enabling LRP")?;
            *card.session = None;
            card.set_known_mode(CryptoMode::Lrp);
            Ok(())
        })
    })
    .await
}

const TT_PERMANENT: &str = "Tag Tamper cannot be disabled once enabled.";

/// `GetTTStatus` (NTAG 424 DNA TagTamper): measures the tamper loop. Plain
/// without a session, Full with one (needed when TTStatusKey is a key).
#[tauri::command]
pub async fn tt_get_status(app: AppHandle) -> AppResult<TtStatus> {
    blocking(app, |st| {
        st.with_card(|card| {
            card.prepare()?;
            card.label("GetTTStatus");
            let (t, s) = card.parts();
            Ok(TtStatus::from_bytes(commands::get_tt_status(t, s)?))
        })
    })
    .await
}

/// SetConfiguration option 07h (needs key 0): `enable` turns Tag Tamper on
/// for good (needs [`Ack::TagTamper`]); `status_key` is the TTStatusKey for
/// GetTTStatus: 0-4, E (free) or F (no access).
#[tauri::command]
pub async fn config_tag_tamper(
    app: AppHandle,
    enable: bool,
    status_key: u32,
    allow: Option<Vec<Ack>>,
) -> AppResult<()> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let key = byte_arg(status_key, "TTStatusKey")?;
        if key > model::MAX_KEY_NO && key != ACCESS_FREE && key != ACCESS_NEVER {
            return Err(AppError::input(
                "TTStatusKey must be a key 0-4, E (free) or F (no access)",
            ));
        }
        if enable {
            require_ack(&allow, Ack::TagTamper, TT_PERMANENT)?;
        }
        st.with_card(|card| {
            card.label("SetConfiguration Tag Tamper");
            op_set_configuration(
                card,
                SET_CONFIG_TAG_TAMPER,
                &[u8::from(enable), key],
                "Configuring Tag Tamper",
            )
        })
    })
    .await
}

/// Configures the failed authentication counter (needs key 0). A limit below
/// 10 or a decrement of 0 can block key 0 for good and needs [`Ack::KeyLockout`].
#[tauri::command]
pub async fn config_failed_ctr(
    app: AppHandle,
    enabled: bool,
    limit: u32,
    decrement: u32,
    allow: Option<Vec<Ack>>,
) -> AppResult<()> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let data = failed_ctr_data(enabled, limit, decrement)?;
        if failed_ctr_is_risky(&data) {
            require_ack(
                &allow,
                Ack::KeyLockout,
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
/// Limit and decrement are sent as given, also when disabling.
fn failed_ctr_data(enabled: bool, limit: u32, decrement: u32) -> AppResult<[u8; 5]> {
    let limit = u16::try_from(limit)
        .ok()
        .filter(|&l| l > 0 || !enabled)
        .ok_or_else(|| AppError::input("The failed-auth limit must be 1..65535"))?;
    let decrement =
        u16::try_from(decrement).map_err(|_| AppError::input("The decrement must be 0..65535"))?;
    let [l0, l1] = limit.to_le_bytes();
    let [d0, d1] = decrement.to_le_bytes();
    Ok([u8::from(enabled), l0, l1, d0, d1])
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
    Ok(hex::encode_upper(model::encode_change_file_settings(
        &input,
    )?))
}

/// Verifies a SUN URL offline.
#[tauri::command]
pub async fn sun_verify(app: AppHandle, input: SunVerifyInput) -> AppResult<SunVerifyResult> {
    blocking(app, move |st| {
        let meta = st.resolve_opt(input.meta_read_key.as_ref())?;
        let file = st.resolve_opt(input.file_read_key.as_ref())?;
        let file_bytes = input
            .file_hex
            .as_deref()
            .map(|h| parse_hex(h, "File"))
            .transpose()?;
        Ok(sun::verify(&SunVerifyRequest {
            url: &input.url,
            sdm: &input.sdm,
            meta_read_key: meta.as_deref(),
            file_read_key: file.as_deref(),
            last_counter: input.last_counter,
            mode: input.mode,
            file: file_bytes.as_deref(),
        }))
    })
    .await
}

// ---------------------------------------------------------------------------
// Commands: console
// ---------------------------------------------------------------------------

/// Sends one raw APDU. Drops the session (except reader pseudo-APDUs, CLA FF); risky native commands need [`Ack::RawRisk`].
#[tauri::command]
pub async fn apdu_raw(
    app: AppHandle,
    hex: String,
    allow: Option<Vec<Ack>>,
) -> AppResult<RawApduResult> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let apdu = parse_hex(&hex, "APDU")?;
        check_raw_apdu(&apdu, &allow)?;
        st.with_card(|card| op_apdu_raw(card, &apdu, &allow))
    })
    .await
}

/// Generic SetConfiguration (`option`, data hex; needs key 0). Random ID, LRP
/// and risky failed-counter values need the same Acks as the specific commands.
#[tauri::command]
pub async fn config_set(
    app: AppHandle,
    option: u32,
    data_hex: String,
    allow: Option<Vec<Ack>>,
) -> AppResult<()> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let option = byte_arg(option, "Option")?;
        let data = parse_hex(&data_hex, "Option data")?;
        st.with_card(|card| {
            let lrp_known = card.known_mode() == Some(CryptoMode::Lrp);
            check_config_acks(option, &data, &allow, lrp_known)?;
            card.label(&format!("SetConfiguration option {option:02X}"));
            op_set_configuration(card, option, &data, "SetConfiguration")?;
            if config_sets_lrp(option, &data) && !lrp_known {
                *card.session = None;
                card.set_known_mode(CryptoMode::Lrp);
            }
            Ok(())
        })
    })
    .await
}

/// ChangeFileSettings with raw data (`FileOption || AccessRights || [SDM…]`).
/// `mode` null = as `file_change_settings`. Acks decided from the bytes.
#[tauri::command]
pub async fn file_change_settings_raw(
    app: AppHandle,
    file_no: u32,
    data_hex: String,
    mode: Option<CommMode>,
    allow: Option<Vec<Ack>>,
) -> AppResult<FileSettings> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let file_no = file_no_arg(file_no)?;
        let data = parse_hex(&data_hex, "Settings data")?;
        check_raw_settings_acks(&data, &allow)?;
        st.with_card(|card| op_file_change_settings_raw(card, file_no, &data, mode, &allow))
    })
    .await
}

/// One native command (code, header, data) with the session's secure
/// messaging. ChangeKey, ChangeFileSettings and SetConfiguration need [`Ack::RawRisk`].
#[tauri::command]
pub async fn native_in_session(
    app: AppHandle,
    cmd: u32,
    header_hex: String,
    data_hex: String,
    mode: CommMode,
    allow: Option<Vec<Ack>>,
) -> AppResult<RawApduResult> {
    let allow = allow.unwrap_or_default();
    blocking(app, move |st| {
        let code = byte_arg(cmd, "Command")?;
        let header = parse_hex(&header_hex, "Header")?;
        let data = parse_hex(&data_hex, "Data")?;
        if RAW_RISKY_COMMANDS.contains(&code) {
            require_ack(
                &allow,
                Ack::RawRisk,
                "This native command can change keys, file settings or the configuration permanently.",
            )?;
        }
        st.with_card(|card| op_native_in_session(card, code, &header, &data, mode))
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

/// Sets the idle auto-lock of the vault, in minutes; 0 = never.
#[tauri::command]
pub async fn vault_set_auto_lock(app: AppHandle, minutes: u32) -> AppResult<VaultStatus> {
    blocking(app, move |st| {
        let mut v = lock(&st.vault);
        v.set_auto_lock_minutes(minutes);
        Ok(v.status())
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
        let mut tag_mode = None;
        let r = {
            let mut card = Card {
                t: &mut t,
                session: &mut slot,
                tag_mode: &mut tag_mode,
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

    #[test]
    fn raw_apdu_risky_commands_need_their_ack() {
        for ins in RAW_RISKY_COMMANDS {
            let apdu = [0x90, ins, 0x00, 0x00, 0x00];
            let e = check_raw_apdu(&apdu, &[]).unwrap_err();
            assert!(matches!(e, AppError::ConfirmationRequired(_)));
            assert!(check_raw_apdu(&apdu, &[Ack::LockForever]).is_err());
            assert!(check_raw_apdu(&apdu, &[Ack::RawRisk]).is_ok());
        }
        assert!(check_raw_apdu(&[0x90, 0x60, 0x00, 0x00, 0x00], &[]).is_ok());
        assert!(check_raw_apdu(&[0x00, 0xA4, 0x04], &[]).is_err());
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
            op_file_change_settings(c, 2, &sdm_lock_input(0xF), &[])
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(s.is_some(), "a refused confirmation keeps the session");
        let (r, _, _) = run_mock(&[], None, |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(0xF), &[Ack::FreeChange])
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
    }

    #[test]
    fn free_change_access_needs_its_ack_before_any_apdu() {
        let (r, s, _) = run_mock(&[], Some(fake_session(0)), |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(ACCESS_FREE), &[])
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(s.is_some());
        let (r, _, _) = run_mock(&[], None, |c| {
            op_file_change_settings(c, 2, &sdm_lock_input(ACCESS_FREE), &[Ack::LockForever])
        });
        assert!(matches!(r, Err(AppError::ConfirmationRequired(_))));
        assert!(check_settings_acks(&sdm_lock_input(ACCESS_FREE), &[Ack::FreeChange]).is_ok());
        assert!(check_settings_acks(&sdm_lock_input(0), &[]).is_ok());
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
            random: false,
            verify: true,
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
}
