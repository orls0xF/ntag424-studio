//! PC/SC reader access: reader discovery and selection, the card connection,
//! the logging [`PcscTransport`] used by the protocol code, and a background
//! monitor that reports reader and tag changes (see `docs/ARCHITECTURE.md`).
//!
//! # Design
//!
//! Every PC/SC call goes through two small internal traits: [`PcscApi`] (used
//! by [`ReaderManager`]) and [`StatusWatcher`] (used by the monitor thread).
//! The production implementations wrap the `pcsc` crate.
//!
//! # Usage from the command layer
//!
//! ```text
//! let mut reader = state.reader.lock()?;           // Mutex<ReaderManager>
//! let mut t = reader.transport()?;                  // (re)connects to the tag if needed
//! if t.card_generation() != session_generation {    // a different tag (or a reconnect):
//!     drop_session();                               // the old session is useless
//! }
//! t.set_label(Some("GetVersion".into()));
//! let version = commands::get_version(&mut t)?;
//! ```
//!
//! The card connection is established lazily: [`ReaderManager::connect`]
//! selects a reader and succeeds even when no tag is present yet, and
//! [`ReaderManager::transport`] connects to whatever tag is on the selected
//! reader. A handle that went stale (tag removed or reset) is detected there
//! with `SCardStatus`, which never sends anything to the tag, and replaced by a
//! fresh connection; each new connection increments
//! [`ReaderManager::card_generation`].
//!
//! The monitor thread ([`ReaderManager::spawn_monitor`]) only calls
//! `SCardListReaders` and `SCardGetStatusChange`. It has no access to the card
//! handle and never transmits APDUs.

use std::ffi::CString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::error::{AppError, AppResult};
use crate::ntag::apdu::{Response, Transport};

/// How long the monitor waits in `SCardGetStatusChange` before re-listing readers.
pub const MONITOR_POLL: Duration = Duration::from_millis(250);

/// Substring that identifies the contactless (PICC) interface of a reader,
/// e.g. "ACS ACR1252 1S CL Reader PICC 0".
const PREFERRED_READER_HINT: &str = "PICC";

/// ACS / PC/SC part 3 pseudo-APDU: GET DATA, anticollision UID.
const APDU_GET_UID: [u8; 5] = [0xFF, 0xCA, 0x00, 0x00, 0x00];
/// ACS / PC/SC part 3 pseudo-APDU: GET DATA, ATS (ISO 14443-4 historical bytes).
const APDU_GET_ATS: [u8; 5] = [0xFF, 0xCA, 0x01, 0x00, 0x00];

const MSG_NO_READER: &str =
    "No reader found. Plug in a PC/SC reader and make sure the smart card service is running.";
const MSG_NO_TAG: &str = "No tag on the reader. Place an NTAG 424 DNA tag on the reader.";
const MSG_NOT_CONNECTED: &str = "No reader connected. Connect to a reader first.";
const MSG_CONNECTION_LOST: &str =
    "The connection to the tag was lost during this operation. Retry the operation.";

// ---------------------------------------------------------------------------
// Types shared with the UI (src/lib/types.ts)
// ---------------------------------------------------------------------------

/// One PC/SC reader as seen by the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderInfo {
    /// Reader name as reported by PC/SC.
    pub name: String,
    /// Whether a tag is in the field of this reader.
    pub card_present: bool,
    /// ATR of the tag, uppercase hex, when a tag is present.
    pub atr: Option<String>,
}

/// Overall reader state: all readers plus the one the app is connected to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReaderStatus {
    /// Every reader currently known to PC/SC.
    pub readers: Vec<ReaderInfo>,
    /// Name of the selected reader, or `None` when not connected (or when the
    /// selected reader is currently unplugged).
    pub connected: Option<String>,
    /// Whether a tag is present on the connected reader.
    pub card_present: bool,
    /// ATR of the tag on the connected reader, uppercase hex.
    pub atr: Option<String>,
}

/// Direction of an APDU log entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ApduDirection {
    /// Command sent to the reader/tag.
    Out,
    /// Response received from the reader/tag.
    In,
}

/// One exchanged APDU, emitted to the UI as the `apdu-log` event.
///
/// For `out` entries `hex` is the full command. For `in` entries `hex` is the
/// response data **without** the status word, which is in `sw`; when the
/// exchange failed at the PC/SC level, `hex` is empty, `sw` is `None` and the
/// error message is appended to `label`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApduLogEntry {
    /// Monotonically increasing id (starts at 1, never reused by a manager).
    pub id: u64,
    /// Wall-clock time in milliseconds since the Unix epoch.
    pub timestamp_ms: u64,
    /// `out` (command) or `in` (response).
    pub direction: ApduDirection,
    /// Uppercase hex, no spaces.
    pub hex: String,
    /// Status word of a response; `None` for commands and failed exchanges.
    pub sw: Option<u16>,
    /// Caller-provided label, e.g. "AuthenticateEV2First 1/2".
    pub label: Option<String>,
    /// Round-trip time of the exchange (on `in` entries only).
    pub duration_ms: Option<f64>,
}

/// Callback receiving every [`ApduLogEntry`]; the Tauri layer uses it to emit
/// `apdu-log` events, so this module does not depend on Tauri.
pub type ApduObserver = Box<dyn Fn(ApduLogEntry) + Send + Sync>;

// ---------------------------------------------------------------------------
// Pure helpers: selection, status, error mapping
// ---------------------------------------------------------------------------

/// Chooses the reader to connect to.
///
/// With an explicit (non-empty) name the reader must exist. Without one, the
/// first reader whose name contains "PICC" wins, otherwise the first reader.
pub(crate) fn pick_reader(readers: &[String], requested: Option<&str>) -> AppResult<String> {
    if readers.is_empty() {
        return Err(AppError::Reader(MSG_NO_READER.into()));
    }
    match requested.map(str::trim).filter(|n| !n.is_empty()) {
        Some(name) => readers
            .iter()
            .find(|r| r.as_str() == name)
            .cloned()
            .ok_or_else(|| {
                AppError::Reader(format!(
                    "Reader \"{name}\" not found. It may have been unplugged."
                ))
            }),
        None => Ok(readers
            .iter()
            .find(|r| r.to_uppercase().contains(PREFERRED_READER_HINT))
            .unwrap_or(&readers[0])
            .clone()),
    }
}

/// Builds a [`ReaderStatus`] from the reader list and the selected reader name.
/// `connected` is reported only while the selected reader is actually present.
pub(crate) fn build_status(readers: Vec<ReaderInfo>, selected: Option<&str>) -> ReaderStatus {
    let current = selected.and_then(|s| readers.iter().find(|r| r.name == s));
    let (connected, card_present, atr) = match current {
        Some(r) => (Some(r.name.clone()), r.card_present, r.atr.clone()),
        None => (None, false, None),
    };
    ReaderStatus {
        readers,
        connected,
        card_present,
        atr,
    }
}

/// Converts a PC/SC reader state into a [`ReaderInfo`].
pub(crate) fn reader_info(name: String, state: pcsc::State, atr: &[u8]) -> ReaderInfo {
    use pcsc::State;
    let card_present = state.contains(State::PRESENT)
        && !state.intersects(State::UNKNOWN | State::UNAVAILABLE | State::IGNORE);
    let atr = (card_present && !atr.is_empty()).then(|| hex::encode_upper(atr));
    ReaderInfo {
        name,
        card_present,
        atr,
    }
}

/// Maps a PC/SC error to an [`AppError::Reader`] with an English, actionable message.
pub(crate) fn map_pcsc_error(e: pcsc::Error) -> AppError {
    use pcsc::Error as E;
    let msg = match e {
        E::NoReadersAvailable => MSG_NO_READER,
        E::UnknownReader | E::ReaderUnavailable => {
            "The selected reader is not available. Check that it is still plugged in."
        }
        E::NoSmartcard => MSG_NO_TAG,
        E::RemovedCard => {
            "The tag was removed from the reader; any authenticated session was lost. \
             Place the tag back and retry."
        }
        E::ResetCard => {
            "The tag was reset by the reader or another program; any authenticated session \
             was lost. Retry the operation."
        }
        E::SharingViolation => {
            "The reader is in use by another program. Close other smart card or NFC \
             applications and try again."
        }
        E::UnresponsiveCard | E::UnpoweredCard | E::UnsupportedCard | E::InvalidAtr => {
            "The tag is not responding. Hold it still on the reader and try again."
        }
        E::CommError | E::CommDataLost => {
            "Communication with the tag failed (it may have moved away from the reader). \
             Retry the operation."
        }
        E::Timeout => "The reader did not answer in time.",
        E::NoService | E::ServiceStopped | E::Shutdown => {
            "The smart card service is not running or was stopped. Plug in a reader and try again."
        }
        E::ProtoMismatch => "The tag does not support the requested protocol.",
        E::Cancelled | E::SystemCancelled | E::CancelledByUser => {
            "The reader operation was cancelled."
        }
        other => return AppError::Reader(format!("Reader error: {other}.")),
    };
    AppError::Reader(msg.to_string())
}

/// Errors after which the card handle cannot be used any more.
fn invalidates_card(e: pcsc::Error) -> bool {
    use pcsc::Error as E;
    matches!(
        e,
        E::RemovedCard
            | E::ResetCard
            | E::NoSmartcard
            | E::UnresponsiveCard
            | E::UnpoweredCard
            | E::InvalidHandle
            | E::UnknownReader
            | E::ReaderUnavailable
            | E::CommError
            | E::CommDataLost
            | E::NoService
            | E::ServiceStopped
            | E::Shutdown
    )
}

/// Errors after which the PC/SC context must be re-established.
fn invalidates_context(e: pcsc::Error) -> bool {
    use pcsc::Error as E;
    matches!(
        e,
        E::NoService | E::ServiceStopped | E::InvalidHandle | E::Shutdown
    )
}

/// Errors that simply mean "there is no reader right now" (macOS stops the
/// PC/SC service when the last reader is unplugged).
fn means_no_reader(e: pcsc::Error) -> bool {
    use pcsc::Error as E;
    matches!(e, E::NoReadersAvailable | E::NoService | E::ServiceStopped)
}

/// Errors where the tag is absent or unusable, but the reader itself is fine.
fn means_no_tag(e: pcsc::Error) -> bool {
    use pcsc::Error as E;
    matches!(
        e,
        E::NoSmartcard | E::RemovedCard | E::UnresponsiveCard | E::UnpoweredCard
    )
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ---------------------------------------------------------------------------
// PC/SC abstraction
// ---------------------------------------------------------------------------

/// The subset of PC/SC used by [`ReaderManager`].
pub(crate) trait PcscApi: Send {
    /// Names of all readers; an empty list when there is none.
    fn list_readers(&mut self) -> Result<Vec<String>, pcsc::Error>;
    /// Current state of the given readers (no waiting, no card access).
    fn reader_infos(&mut self, names: &[String]) -> Result<Vec<ReaderInfo>, pcsc::Error>;
    /// Connects to the tag on `reader` (shared mode, any protocol).
    fn connect(&mut self, reader: &str) -> Result<Box<dyn CardLink>, pcsc::Error>;
}

/// A connected card handle.
pub(crate) trait CardLink: Send {
    /// Sends one APDU and returns the raw response (data plus status word).
    fn transmit(&mut self, apdu: &[u8]) -> Result<Vec<u8>, pcsc::Error>;
    /// Checks that the handle is still valid (tag not removed or reset)
    /// without sending anything to the tag.
    fn check(&mut self) -> Result<(), pcsc::Error>;
    /// Closes the handle, resetting the tag when `reset` is true.
    fn close(self: Box<Self>, reset: bool);
}

/// Source of reader snapshots for the monitor thread. Implementations must
/// never transmit APDUs.
pub(crate) trait StatusWatcher: Send {
    /// Waits up to `timeout` for a reader or tag change, then returns the
    /// current list of readers.
    fn wait(&mut self, timeout: Duration) -> Result<Vec<ReaderInfo>, pcsc::Error>;
}

type WatcherFactory = Arc<dyn Fn() -> Box<dyn StatusWatcher> + Send + Sync>;

/// Production [`PcscApi`] over the `pcsc` crate, with a lazily (re)established context.
struct PcscBackend {
    ctx: Option<pcsc::Context>,
}

impl PcscBackend {
    fn context(&mut self) -> Result<pcsc::Context, pcsc::Error> {
        if let Some(ctx) = &self.ctx {
            return Ok(ctx.clone());
        }
        let ctx = pcsc::Context::establish(pcsc::Scope::User)?;
        self.ctx = Some(ctx.clone());
        Ok(ctx)
    }

    /// Drops the context after errors that make it unusable.
    fn track<T>(&mut self, r: Result<T, pcsc::Error>) -> Result<T, pcsc::Error> {
        if let Err(e) = &r
            && invalidates_context(*e)
        {
            self.ctx = None;
        }
        r
    }
}

impl PcscApi for PcscBackend {
    fn list_readers(&mut self) -> Result<Vec<String>, pcsc::Error> {
        let r = self.context().and_then(|ctx| ctx.list_readers_owned());
        match self.track(r) {
            Ok(names) => Ok(names
                .iter()
                .map(|n| n.to_string_lossy().into_owned())
                .collect()),
            Err(e) if means_no_reader(e) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    fn reader_infos(&mut self, names: &[String]) -> Result<Vec<ReaderInfo>, pcsc::Error> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let mut states = Vec::with_capacity(names.len());
        for name in names {
            let cname = CString::new(name.as_str()).map_err(|_| pcsc::Error::UnknownReader)?;
            states.push(pcsc::ReaderState::new(cname, pcsc::State::UNAWARE));
        }
        let r = self.context().and_then(|ctx| {
            match ctx.get_status_change(Duration::ZERO, &mut states) {
                Ok(()) | Err(pcsc::Error::Timeout) => Ok(()),
                Err(e) => Err(e),
            }
        });
        self.track(r)?;
        Ok(states
            .iter()
            .map(|s| {
                reader_info(
                    s.name().to_string_lossy().into_owned(),
                    s.event_state(),
                    s.atr(),
                )
            })
            .collect())
    }

    fn connect(&mut self, reader: &str) -> Result<Box<dyn CardLink>, pcsc::Error> {
        let cname = CString::new(reader).map_err(|_| pcsc::Error::UnknownReader)?;
        let r = self
            .context()
            .and_then(|ctx| ctx.connect(&cname, pcsc::ShareMode::Shared, pcsc::Protocols::ANY));
        let card = self.track(r)?;
        Ok(Box::new(PcscCard { card }))
    }
}

/// Production [`CardLink`] over a `pcsc::Card`.
struct PcscCard {
    card: pcsc::Card,
}

impl CardLink for PcscCard {
    fn transmit(&mut self, apdu: &[u8]) -> Result<Vec<u8>, pcsc::Error> {
        let mut buf = vec![0u8; pcsc::MAX_BUFFER_SIZE_EXTENDED];
        let n = self.card.transmit(apdu, &mut buf)?.len();
        buf.truncate(n);
        Ok(buf)
    }

    fn check(&mut self) -> Result<(), pcsc::Error> {
        self.card.status2_owned().map(|_| ())
    }

    fn close(self: Box<Self>, reset: bool) {
        let disposition = if reset {
            pcsc::Disposition::ResetCard
        } else {
            pcsc::Disposition::LeaveCard
        };
        // On failure the returned card is dropped, which disconnects it anyway.
        let _ = self.card.disconnect(disposition);
    }
}

/// Production [`StatusWatcher`]: `SCardGetStatusChange` on every reader plus
/// the PnP notification pseudo-reader (when the platform supports it).
struct PcscWatcher {
    ctx: Option<pcsc::Context>,
    states: Vec<pcsc::ReaderState>,
    pnp_supported: bool,
}

impl PcscWatcher {
    fn new() -> Self {
        PcscWatcher {
            ctx: None,
            states: Vec::new(),
            pnp_supported: true,
        }
    }

    fn is_pnp(state: &pcsc::ReaderState) -> bool {
        state.name() == pcsc::PNP_NOTIFICATION()
    }

    /// Current readers, skipping the PnP entry and readers that just vanished.
    fn snapshot(&self) -> Vec<ReaderInfo> {
        let dead = pcsc::State::UNKNOWN | pcsc::State::IGNORE;
        self.states
            .iter()
            .filter(|s| !Self::is_pnp(s) && !s.event_state().intersects(dead))
            .map(|s| {
                reader_info(
                    s.name().to_string_lossy().into_owned(),
                    s.event_state(),
                    s.atr(),
                )
            })
            .collect()
    }

    fn wait_on(
        &mut self,
        ctx: &pcsc::Context,
        timeout: Duration,
    ) -> Result<Vec<ReaderInfo>, pcsc::Error> {
        use pcsc::State;
        let dead = State::UNKNOWN | State::IGNORE;

        // A PnP entry reported as unknown means the platform does not support it.
        if self
            .states
            .iter()
            .any(|s| Self::is_pnp(s) && s.event_state().intersects(dead))
        {
            self.pnp_supported = false;
        }
        let pnp_supported = self.pnp_supported;
        self.states.retain(|s| {
            if Self::is_pnp(s) {
                pnp_supported
            } else {
                !s.event_state().intersects(dead)
            }
        });
        if pnp_supported && !self.states.iter().any(Self::is_pnp) {
            self.states.push(pcsc::ReaderState::new(
                pcsc::PNP_NOTIFICATION(),
                State::UNAWARE,
            ));
        }

        // Track exactly the readers that are currently listed.
        let names = match ctx.list_readers_owned() {
            Ok(names) => names,
            Err(pcsc::Error::NoReadersAvailable) => Vec::new(),
            Err(e) => return Err(e),
        };
        self.states
            .retain(|s| Self::is_pnp(s) || names.iter().any(|n| n.as_c_str() == s.name()));
        for name in names {
            if !self.states.iter().any(|s| s.name() == name.as_c_str()) {
                self.states
                    .push(pcsc::ReaderState::new(name, State::UNAWARE));
            }
        }

        if self.states.is_empty() {
            // Nothing to wait on (no reader and no PnP support): plain poll.
            std::thread::sleep(timeout);
            return Ok(Vec::new());
        }
        for s in &mut self.states {
            s.sync_current_state();
        }
        match ctx.get_status_change(timeout, &mut self.states) {
            Ok(()) | Err(pcsc::Error::Timeout) | Err(pcsc::Error::Cancelled) => Ok(self.snapshot()),
            Err(
                pcsc::Error::UnknownReader
                | pcsc::Error::InvalidParameter
                | pcsc::Error::InvalidValue
                | pcsc::Error::ReaderUnavailable,
            ) if self.states.iter().any(Self::is_pnp) => {
                // Some PC/SC implementations reject the PnP pseudo-reader outright.
                self.pnp_supported = false;
                self.states.retain(|s| !Self::is_pnp(s));
                Ok(self.snapshot())
            }
            Err(e) => {
                self.states.clear();
                Err(e)
            }
        }
    }
}

impl StatusWatcher for PcscWatcher {
    fn wait(&mut self, timeout: Duration) -> Result<Vec<ReaderInfo>, pcsc::Error> {
        let ctx = match &self.ctx {
            Some(ctx) => ctx.clone(),
            None => {
                let ctx = pcsc::Context::establish(pcsc::Scope::User)?;
                self.states.clear();
                self.pnp_supported = true;
                self.ctx = Some(ctx.clone());
                ctx
            }
        };
        let r = self.wait_on(&ctx, timeout);
        if let Err(e) = &r
            && invalidates_context(*e)
        {
            self.ctx = None;
            self.states.clear();
        }
        r
    }
}

// ---------------------------------------------------------------------------
// ReaderManager
// ---------------------------------------------------------------------------

/// Owns the reader selection and the card connection.
///
/// Meant to live in the Tauri state behind a `Mutex`; it is `Send`.
pub struct ReaderManager {
    api: Box<dyn PcscApi>,
    watcher_factory: WatcherFactory,
    /// Selected reader, shared with the monitor thread.
    selected: Arc<Mutex<Option<String>>>,
    card: Option<Box<dyn CardLink>>,
    generation: u64,
    last_log_id: u64,
    observer: Option<ApduObserver>,
}

impl Default for ReaderManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ReaderManager {
    /// Creates a manager over the system PC/SC service. Nothing is contacted
    /// until the first call that needs it.
    pub fn new() -> Self {
        Self::with_backend(
            Box::new(PcscBackend { ctx: None }),
            Arc::new(|| Box::new(PcscWatcher::new()) as Box<dyn StatusWatcher>),
        )
    }

    /// Creates a manager over the given PC/SC implementations.
    pub(crate) fn with_backend(api: Box<dyn PcscApi>, watcher_factory: WatcherFactory) -> Self {
        ReaderManager {
            api,
            watcher_factory,
            selected: Arc::new(Mutex::new(None)),
            card: None,
            generation: 0,
            last_log_id: 0,
            observer: None,
        }
    }

    /// Installs (or removes) the callback that receives every APDU log entry.
    pub fn set_apdu_observer(&mut self, observer: Option<ApduObserver>) {
        self.observer = observer;
    }

    /// Lists all readers with their tag presence and ATR.
    pub fn list(&mut self) -> AppResult<Vec<ReaderInfo>> {
        let names = self.api.list_readers().map_err(map_pcsc_error)?;
        match self.api.reader_infos(&names) {
            Ok(infos) => Ok(infos),
            // A reader unplugged between the two calls: report what we know.
            Err(e) if means_no_reader(e) || matches!(e, pcsc::Error::UnknownReader) => Ok(names
                .into_iter()
                .map(|name| ReaderInfo {
                    name,
                    card_present: false,
                    atr: None,
                })
                .collect()),
            Err(e) => Err(map_pcsc_error(e)),
        }
    }

    /// Current status: all readers plus the selected one.
    pub fn status(&mut self) -> AppResult<ReaderStatus> {
        let readers = self.list()?;
        Ok(build_status(readers, self.connected_reader().as_deref()))
    }

    /// Name of the selected reader, if any (even if currently unplugged).
    pub fn connected_reader(&self) -> Option<String> {
        lock(&self.selected).clone()
    }

    /// Selects a reader and connects to its tag if one is present.
    ///
    /// `name = None` picks the first reader whose name contains "PICC", else
    /// the first reader. Succeeds without a tag on the reader (the connection
    /// is then made by [`transport`](Self::transport) later). Fails when no
    /// reader exists, the name is unknown, or another program holds the
    /// reader exclusively.
    pub fn connect(&mut self, name: Option<String>) -> AppResult<ReaderStatus> {
        let names = self.api.list_readers().map_err(map_pcsc_error)?;
        let target = pick_reader(&names, name.as_deref())?;
        self.drop_card(true);
        *lock(&self.selected) = None;
        match self.api.connect(&target) {
            Ok(card) => {
                self.card = Some(card);
                self.generation += 1;
            }
            Err(e) if means_no_tag(e) => {}
            Err(e) => return Err(map_pcsc_error(e)),
        }
        *lock(&self.selected) = Some(target);
        self.status()
    }

    /// Disconnects from the tag (resetting it, which ends any authenticated
    /// session on the tag) and clears the reader selection.
    pub fn disconnect(&mut self) -> AppResult<ReaderStatus> {
        self.drop_card(true);
        *lock(&self.selected) = None;
        self.status()
    }

    /// Number of card connections made so far. It changes whenever a new
    /// connection to a tag is established (another tag, or the same tag after
    /// removal or reset), which means any authenticated session must be dropped.
    pub fn card_generation(&self) -> u64 {
        self.generation
    }

    /// Makes sure a usable connection to the tag on the selected reader exists,
    /// replacing a stale one. Never sends anything to the tag.
    pub fn ensure_card(&mut self) -> AppResult<()> {
        let reader = self
            .connected_reader()
            .ok_or_else(|| AppError::Reader(MSG_NOT_CONNECTED.into()))?;
        if let Some(card) = self.card.as_mut() {
            if card.check().is_ok() {
                return Ok(());
            }
            self.drop_card(false);
        }
        let card = self.api.connect(&reader).map_err(map_pcsc_error)?;
        self.card = Some(card);
        self.generation += 1;
        Ok(())
    }

    /// Returns a [`Transport`] over the tag on the selected reader, connecting
    /// (or reconnecting) first when needed. Check
    /// [`card_generation`](Self::card_generation) afterwards to detect a new tag.
    pub fn transport(&mut self) -> AppResult<PcscTransport<'_>> {
        self.ensure_card()?;
        Ok(PcscTransport {
            manager: self,
            label: None,
        })
    }

    /// Reads the anticollision UID with the reader pseudo-APDU `FF CA 00 00 00`.
    ///
    /// Returns `Ok(None)` when the reader does not support it (non-9000 status
    /// word). Reader errors (no tag, tag removed…) are returned as errors.
    /// Call it before authenticating: on readers without the pseudo-APDU the
    /// command reaches the tag.
    pub fn get_uid(&mut self) -> AppResult<Option<Vec<u8>>> {
        self.get_data(&APDU_GET_UID, "GET DATA (UID)")
    }

    /// Reads the ATS with the reader pseudo-APDU `FF CA 01 00 00`; same error
    /// handling as [`get_uid`](Self::get_uid).
    pub fn get_ats(&mut self) -> AppResult<Option<Vec<u8>>> {
        self.get_data(&APDU_GET_ATS, "GET DATA (ATS)")
    }

    /// Spawns the monitor thread, which calls `callback` with a fresh
    /// [`ReaderStatus`] at start and then whenever readers, tags or the
    /// selection change. It polls with a 250 ms `SCardGetStatusChange` timeout
    /// and never transmits APDUs. Stop it with [`MonitorHandle::stop`] (or by
    /// dropping the handle).
    pub fn spawn_monitor(
        &self,
        callback: impl Fn(ReaderStatus) + Send + 'static,
    ) -> AppResult<MonitorHandle> {
        let selected = Arc::clone(&self.selected);
        let factory = Arc::clone(&self.watcher_factory);
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("pcsc-monitor".into())
            .spawn(move || {
                let mut watcher = factory();
                run_monitor(
                    watcher.as_mut(),
                    &selected,
                    &thread_stop,
                    MONITOR_POLL,
                    &callback,
                );
            })
            .map_err(|e| AppError::Reader(format!("Could not start the reader monitor: {e}.")))?;
        Ok(MonitorHandle {
            stop,
            thread: Some(thread),
        })
    }

    fn get_data(&mut self, apdu: &[u8], label: &str) -> AppResult<Option<Vec<u8>>> {
        let mut t = self.transport()?;
        t.set_label(Some(label.to_string()));
        let resp = t.transmit(apdu)?;
        Ok((resp.sw() == 0x9000 && !resp.data.is_empty()).then_some(resp.data))
    }

    fn drop_card(&mut self, reset: bool) {
        if let Some(card) = self.card.take() {
            card.close(reset);
        }
    }

    fn emit(
        &mut self,
        direction: ApduDirection,
        hex: String,
        sw: Option<u16>,
        label: Option<String>,
        duration_ms: Option<f64>,
    ) {
        self.last_log_id += 1;
        if let Some(observer) = &self.observer {
            observer(ApduLogEntry {
                id: self.last_log_id,
                timestamp_ms: now_ms(),
                direction,
                hex,
                sw,
                label,
                duration_ms,
            });
        }
    }

    /// Sends one APDU over the current card handle, logging both directions.
    /// Never reconnects: a lost handle mid-operation is an error.
    fn exchange(&mut self, apdu: &[u8], label: Option<&str>) -> AppResult<Response> {
        if apdu.is_empty() {
            return Err(AppError::input("Empty APDU."));
        }
        let Some(mut card) = self.card.take() else {
            return Err(AppError::Reader(MSG_CONNECTION_LOST.into()));
        };
        self.emit(
            ApduDirection::Out,
            hex::encode_upper(apdu),
            None,
            label.map(str::to_owned),
            None,
        );
        let started = Instant::now();
        let result = card.transmit(apdu);
        let elapsed = Some(started.elapsed().as_secs_f64() * 1000.0);
        match result {
            Ok(raw) => {
                self.card = Some(card);
                match Response::from_raw(&raw) {
                    Ok(resp) => {
                        self.emit(
                            ApduDirection::In,
                            hex::encode_upper(&resp.data),
                            Some(resp.sw()),
                            label.map(str::to_owned),
                            elapsed,
                        );
                        Ok(resp)
                    }
                    Err(err) => {
                        let note = with_note(label, &err.to_string());
                        self.emit(
                            ApduDirection::In,
                            hex::encode_upper(&raw),
                            None,
                            Some(note),
                            elapsed,
                        );
                        Err(err)
                    }
                }
            }
            Err(e) => {
                if invalidates_card(e) {
                    card.close(false);
                } else {
                    self.card = Some(card);
                }
                let err = map_pcsc_error(e);
                let note = with_note(label, &format!("no response: {err}"));
                self.emit(ApduDirection::In, String::new(), None, Some(note), elapsed);
                Err(err)
            }
        }
    }
}

fn with_note(label: Option<&str>, note: &str) -> String {
    match label {
        Some(l) => format!("{l} ({note})"),
        None => note.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Transport
// ---------------------------------------------------------------------------

/// [`Transport`] over the connected tag. Every exchange is timed, gets a
/// monotonically increasing log id and is reported to the APDU observer.
pub struct PcscTransport<'a> {
    manager: &'a mut ReaderManager,
    label: Option<String>,
}

impl PcscTransport<'_> {
    /// Sets the label attached to the log entries of the following APDUs
    /// (e.g. "AuthenticateEV2First 1/2"); `None` clears it.
    pub fn set_label(&mut self, label: Option<String>) {
        self.label = label;
    }

    /// Builder-style variant of [`set_label`](Self::set_label).
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The current label.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// See [`ReaderManager::card_generation`].
    pub fn card_generation(&self) -> u64 {
        self.manager.card_generation()
    }
}

impl Transport for PcscTransport<'_> {
    fn transmit(&mut self, apdu: &[u8]) -> Result<Response, AppError> {
        self.manager.exchange(apdu, self.label.as_deref())
    }
}

// ---------------------------------------------------------------------------
// Monitor
// ---------------------------------------------------------------------------

/// Handle to the monitor thread started by [`ReaderManager::spawn_monitor`].
/// Dropping it stops the thread too.
pub struct MonitorHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MonitorHandle {
    /// Stops the monitor and waits for the thread to exit (at most one poll
    /// interval, 250 ms).
    pub fn stop(mut self) {
        self.shutdown();
    }

    /// Whether the monitor thread is still running.
    pub fn is_running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic in the callback must not propagate into the caller.
            let _ = thread.join();
        }
    }
}

impl Drop for MonitorHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Monitor loop: waits for changes and reports each distinct status once.
fn run_monitor(
    watcher: &mut dyn StatusWatcher,
    selected: &Mutex<Option<String>>,
    stop: &AtomicBool,
    poll: Duration,
    callback: &dyn Fn(ReaderStatus),
) {
    let mut last: Option<ReaderStatus> = None;
    while !stop.load(Ordering::Acquire) {
        let readers = match watcher.wait(poll) {
            Ok(readers) => readers,
            Err(e) => {
                // Back off so a persistent error does not spin the CPU.
                std::thread::sleep(poll);
                if means_no_reader(e) {
                    Vec::new()
                } else {
                    continue;
                }
            }
        };
        if stop.load(Ordering::Acquire) {
            break;
        }
        let status = build_status(readers, lock(selected).as_deref());
        if last.as_ref() != Some(&status) {
            callback(status.clone());
            last = Some(status);
        }
    }
}
