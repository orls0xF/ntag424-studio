//! PC/SC reader access: reader discovery and selection, the card connection,
//! the logging [`PcscTransport`] used by the protocol code, and a background
//! monitor that reports reader and tag changes (see `docs/ARCHITECTURE.md`).
//!
//! # Design
//!
//! Every PC/SC call goes through two small internal traits: [`PcscApi`] (used
//! by [`ReaderManager`]) and [`StatusWatcher`] (used by the monitor thread).
//! The production implementations wrap the `pcsc` crate; the unit tests use
//! fakes, so the selection, status, logging and error-mapping logic is tested
//! without a PC/SC service, a reader or a tag.
//!
//! # Usage from the command layer
//!
//! ```ignore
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

    /// Creates a manager over custom PC/SC implementations (tests).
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

// ---------------------------------------------------------------------------
// Tests (fakes only: no pcsc::Context is ever created)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::mpsc;

    const PICC: &str = "ACS ACR1252 1S CL Reader PICC 0";
    const SAM: &str = "ACS ACR1252 1S CL Reader SAM 0";
    const ATR: [u8; 4] = [0x3B, 0x81, 0x80, 0x01];

    // ---- fakes ----

    struct FakeReader {
        name: String,
        card: bool,
    }

    #[derive(Default)]
    struct World {
        readers: Vec<FakeReader>,
        list_error: Option<pcsc::Error>,
        connect_error: Option<pcsc::Error>,
        /// Incremented whenever the tag is removed, replaced or reset.
        card_epoch: u64,
        /// Scripted transmit results (raw response or error).
        responses: VecDeque<Result<Vec<u8>, pcsc::Error>>,
        sent: Vec<Vec<u8>>,
        connects: usize,
        closes: Vec<bool>,
    }

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<World>>);

    impl Shared {
        fn with_readers(readers: &[(&str, bool)]) -> Self {
            let s = Shared::default();
            s.world().readers = readers
                .iter()
                .map(|(n, c)| FakeReader {
                    name: n.to_string(),
                    card: *c,
                })
                .collect();
            s
        }
        fn world(&self) -> MutexGuard<'_, World> {
            lock(&self.0)
        }
        fn script(&self, raw: &[&str]) {
            let mut w = self.world();
            for r in raw {
                w.responses
                    .push_back(Ok(hex::decode(r.replace(' ', "")).unwrap()));
            }
        }
        fn replace_card(&self) {
            self.world().card_epoch += 1;
        }
        fn set_card(&self, reader: &str, present: bool) {
            let mut w = self.world();
            if let Some(r) = w.readers.iter_mut().find(|r| r.name == reader) {
                r.card = present;
            }
            w.card_epoch += 1;
        }
    }

    struct FakeApi(Shared);
    struct FakeCard {
        world: Shared,
        epoch: u64,
    }

    impl PcscApi for FakeApi {
        fn list_readers(&mut self) -> Result<Vec<String>, pcsc::Error> {
            let w = self.0.world();
            match w.list_error {
                Some(e) if means_no_reader(e) => Ok(Vec::new()),
                Some(e) => Err(e),
                None => Ok(w.readers.iter().map(|r| r.name.clone()).collect()),
            }
        }
        fn reader_infos(&mut self, names: &[String]) -> Result<Vec<ReaderInfo>, pcsc::Error> {
            let w = self.0.world();
            names
                .iter()
                .map(|n| {
                    let r = w
                        .readers
                        .iter()
                        .find(|r| &r.name == n)
                        .ok_or(pcsc::Error::UnknownReader)?;
                    let state = if r.card {
                        pcsc::State::PRESENT
                    } else {
                        pcsc::State::EMPTY
                    };
                    Ok(reader_info(
                        n.clone(),
                        state,
                        if r.card { &ATR } else { &[] },
                    ))
                })
                .collect()
        }
        fn connect(&mut self, reader: &str) -> Result<Box<dyn CardLink>, pcsc::Error> {
            let mut w = self.0.world();
            if let Some(e) = w.connect_error {
                return Err(e);
            }
            let r = w
                .readers
                .iter()
                .find(|r| r.name == reader)
                .ok_or(pcsc::Error::UnknownReader)?;
            if !r.card {
                return Err(pcsc::Error::NoSmartcard);
            }
            w.connects += 1;
            Ok(Box::new(FakeCard {
                world: self.0.clone(),
                epoch: w.card_epoch,
            }))
        }
    }

    impl CardLink for FakeCard {
        fn transmit(&mut self, apdu: &[u8]) -> Result<Vec<u8>, pcsc::Error> {
            let mut w = self.world.world();
            if w.card_epoch != self.epoch {
                return Err(pcsc::Error::RemovedCard);
            }
            w.sent.push(apdu.to_vec());
            w.responses
                .pop_front()
                .unwrap_or(Err(pcsc::Error::UnresponsiveCard))
        }
        fn check(&mut self) -> Result<(), pcsc::Error> {
            if self.world.world().card_epoch == self.epoch {
                Ok(())
            } else {
                Err(pcsc::Error::RemovedCard)
            }
        }
        fn close(self: Box<Self>, reset: bool) {
            self.world.world().closes.push(reset);
        }
    }

    fn no_watcher() -> WatcherFactory {
        Arc::new(|| Box::new(ScriptedWatcher::new(Vec::new(), None)) as Box<dyn StatusWatcher>)
    }

    fn manager(shared: &Shared) -> ReaderManager {
        ReaderManager::with_backend(Box::new(FakeApi(shared.clone())), no_watcher())
    }

    fn capture(m: &mut ReaderManager) -> Arc<Mutex<Vec<ApduLogEntry>>> {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&log);
        m.set_apdu_observer(Some(Box::new(move |e| lock(&sink).push(e))));
        log
    }

    fn info(name: &str, card: bool) -> ReaderInfo {
        ReaderInfo {
            name: name.into(),
            card_present: card,
            atr: card.then(|| "3B818001".into()),
        }
    }

    fn reader_err(r: AppResult<impl std::fmt::Debug>) -> String {
        match r {
            Err(e @ AppError::Reader(_)) => e.to_string(),
            other => panic!("expected a reader error, got {other:?}"),
        }
    }

    // ---- pure helpers ----

    #[test]
    fn pick_prefers_picc_then_first() {
        let readers = vec![SAM.to_string(), PICC.to_string()];
        assert_eq!(pick_reader(&readers, None).unwrap(), PICC);
        assert_eq!(pick_reader(&readers, Some("  ")).unwrap(), PICC);
        let others = vec![
            "Generic Reader A".to_string(),
            "Generic Reader B".to_string(),
        ];
        assert_eq!(pick_reader(&others, None).unwrap(), "Generic Reader A");
        let lower = vec!["x".to_string(), "reader picc".to_string()];
        assert_eq!(pick_reader(&lower, None).unwrap(), "reader picc");
    }

    #[test]
    fn pick_explicit_name_must_exist() {
        let readers = vec![SAM.to_string(), PICC.to_string()];
        assert_eq!(pick_reader(&readers, Some(SAM)).unwrap(), SAM);
        let err = reader_err(pick_reader(&readers, Some("Missing")));
        assert!(err.contains("\"Missing\" not found"), "{err}");
        let err = reader_err(pick_reader(&[], None));
        assert!(err.starts_with("No reader found"), "{err}");
    }

    #[test]
    fn status_reports_selected_reader_only_when_present() {
        let readers = vec![info(SAM, false), info(PICC, true)];
        let s = build_status(readers.clone(), Some(PICC));
        assert_eq!(s.connected.as_deref(), Some(PICC));
        assert!(s.card_present);
        assert_eq!(s.atr.as_deref(), Some("3B818001"));
        assert_eq!(s.readers.len(), 2);

        let s = build_status(readers.clone(), Some("Unplugged"));
        assert_eq!((s.connected, s.card_present, s.atr), (None, false, None));
        let s = build_status(readers, None);
        assert_eq!(s.connected, None);
    }

    #[test]
    fn reader_info_from_pcsc_state() {
        use pcsc::State;
        let r = reader_info("R".into(), State::PRESENT | State::INUSE, &ATR);
        assert_eq!(r, info("R", true));
        let r = reader_info("R".into(), State::EMPTY, &ATR);
        assert_eq!(
            r,
            ReaderInfo {
                name: "R".into(),
                card_present: false,
                atr: None
            }
        );
        let r = reader_info("R".into(), State::PRESENT | State::MUTE, &[]);
        assert_eq!((r.card_present, r.atr), (true, None));
        let r = reader_info("R".into(), State::PRESENT | State::UNAVAILABLE, &ATR);
        assert!(!r.card_present);
    }

    #[test]
    fn pcsc_errors_map_to_english_reader_errors() {
        let cases = [
            (pcsc::Error::NoReadersAvailable, "No reader found"),
            (pcsc::Error::NoSmartcard, "No tag on the reader"),
            (pcsc::Error::RemovedCard, "The tag was removed"),
            (pcsc::Error::ResetCard, "The tag was reset"),
            (pcsc::Error::SharingViolation, "in use by another program"),
            (pcsc::Error::UnresponsiveCard, "not responding"),
            (pcsc::Error::ReaderUnavailable, "not available"),
            (pcsc::Error::NoService, "smart card service"),
            (pcsc::Error::InsufficientBuffer, "Reader error: "),
        ];
        for (e, needle) in cases {
            let err = map_pcsc_error(e);
            assert_eq!(err.code(), "reader");
            let msg = err.to_string();
            assert!(msg.contains(needle), "{e:?}: {msg}");
            assert!(msg.is_ascii());
        }
    }

    #[test]
    fn ui_types_serialize_camel_case() {
        let s = build_status(vec![info(PICC, true)], Some(PICC));
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["cardPresent"], true);
        assert_eq!(v["readers"][0]["cardPresent"], true);
        assert_eq!(v["connected"], PICC);
        let e = ApduLogEntry {
            id: 7,
            timestamp_ms: 1,
            direction: ApduDirection::In,
            hex: "AB".into(),
            sw: Some(0x9100),
            label: None,
            duration_ms: Some(1.5),
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["direction"], "in");
        assert_eq!(v["timestampMs"], 1);
        assert_eq!(v["durationMs"], 1.5);
        assert_eq!(v["sw"], 0x9100);
        assert!(v["label"].is_null());
    }

    // ---- manager ----

    #[test]
    fn connect_selects_picc_and_reports_status() {
        let shared = Shared::with_readers(&[(SAM, false), (PICC, true)]);
        let mut m = manager(&shared);
        let s = m.connect(None).unwrap();
        assert_eq!(s.connected.as_deref(), Some(PICC));
        assert!(s.card_present);
        assert_eq!(s.atr.as_deref(), Some("3B818001"));
        assert_eq!(m.card_generation(), 1);
        assert_eq!(shared.world().connects, 1);
    }

    #[test]
    fn connect_without_tag_selects_reader_and_connects_later() {
        let shared = Shared::with_readers(&[(PICC, false)]);
        let mut m = manager(&shared);
        let s = m.connect(Some(PICC.into())).unwrap();
        assert_eq!(s.connected.as_deref(), Some(PICC));
        assert!(!s.card_present);
        assert_eq!(m.card_generation(), 0);

        let err = reader_err(m.transport().map(|_| ()));
        assert!(err.starts_with("No tag on the reader"), "{err}");

        shared.set_card(PICC, true);
        shared.script(&["9000"]);
        let mut t = m.transport().unwrap();
        assert_eq!(t.card_generation(), 1);
        assert_eq!(t.transmit(&[0x00, 0xA4, 0x04, 0x00]).unwrap().sw(), 0x9000);
    }

    #[test]
    fn connect_errors() {
        let shared = Shared::with_readers(&[]);
        let mut m = manager(&shared);
        assert!(reader_err(m.connect(None)).starts_with("No reader found"));

        let shared = Shared::with_readers(&[(PICC, true)]);
        shared.world().connect_error = Some(pcsc::Error::SharingViolation);
        let mut m = manager(&shared);
        assert!(reader_err(m.connect(None)).contains("in use by another program"));
        assert_eq!(m.connected_reader(), None);

        let mut m = manager(&Shared::with_readers(&[(PICC, true)]));
        assert!(reader_err(m.connect(Some("Nope".into()))).contains("not found"));
    }

    #[test]
    fn list_and_status_without_service() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        shared.world().list_error = Some(pcsc::Error::NoService);
        let mut m = manager(&shared);
        assert!(m.list().unwrap().is_empty());
        assert_eq!(m.status().unwrap(), ReaderStatus::default());
    }

    #[test]
    fn transport_requires_connection() {
        let mut m = manager(&Shared::with_readers(&[(PICC, true)]));
        let err = reader_err(m.transport().map(|_| ()));
        assert!(err.starts_with("No reader connected"), "{err}");
    }

    #[test]
    fn transmit_logs_both_directions_with_increasing_ids() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        let log = capture(&mut m);
        m.connect(None).unwrap();
        shared.script(&["0102 91AF", "91 00"]);

        let mut t = m.transport().unwrap().with_label("GetVersion 1/3");
        let r = t.transmit(&[0x90, 0x60, 0x00, 0x00, 0x00]).unwrap();
        assert_eq!((r.data.as_slice(), r.sw()), (&[0x01, 0x02][..], 0x91AF));
        t.set_label(None);
        assert_eq!(
            t.transmit(&[0x90, 0xAF, 0x00, 0x00, 0x00]).unwrap().sw(),
            0x9100
        );

        let log = lock(&log);
        assert_eq!(log.len(), 4);
        assert_eq!(
            log.iter().map(|e| e.id).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(log[0].direction, ApduDirection::Out);
        assert_eq!(log[0].hex, "9060000000");
        assert_eq!((log[0].sw, log[0].duration_ms), (None, None));
        assert_eq!(log[0].label.as_deref(), Some("GetVersion 1/3"));
        assert_eq!(log[1].direction, ApduDirection::In);
        assert_eq!((log[1].hex.as_str(), log[1].sw), ("0102", Some(0x91AF)));
        assert!(log[1].duration_ms.is_some_and(|d| d >= 0.0));
        assert_eq!(log[1].label.as_deref(), Some("GetVersion 1/3"));
        assert_eq!(log[3].label, None);
        assert_eq!((log[3].hex.as_str(), log[3].sw), ("", Some(0x9100)));
        assert!(log[3].timestamp_ms >= log[0].timestamp_ms);
    }

    #[test]
    fn removal_mid_operation_fails_then_reconnects_with_new_generation() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        let log = capture(&mut m);
        m.connect(None).unwrap();
        let generation = m.card_generation();

        let mut t = m.transport().unwrap().with_label("ReadData");
        shared.replace_card();
        let err = reader_err(t.transmit(&[0x90, 0xAD, 0x00, 0x00, 0x00]));
        assert!(err.starts_with("The tag was removed"), "{err}");
        // The handle is gone: no silent reconnect in the middle of an operation.
        let err = reader_err(t.transmit(&[0x90, 0xAF, 0x00, 0x00, 0x00]));
        assert!(
            err.starts_with("The connection to the tag was lost"),
            "{err}"
        );

        {
            let log = lock(&log);
            assert_eq!(log.len(), 2);
            assert_eq!((log[1].hex.as_str(), log[1].sw), ("", None));
            assert!(
                log[1]
                    .label
                    .as_deref()
                    .is_some_and(|l| l.starts_with("ReadData (no response: The tag was removed"))
            );
        }
        assert_eq!(shared.world().closes, vec![false]);

        shared.script(&["9000"]);
        let mut t = m.transport().unwrap();
        assert_eq!(t.card_generation(), generation + 1);
        assert_eq!(t.transmit(&[0x00, 0xA4, 0x04, 0x00]).unwrap().sw(), 0x9000);
    }

    #[test]
    fn stale_handle_is_replaced_before_a_command_without_sending_anything() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        m.connect(None).unwrap();
        shared.replace_card();
        let t = m.transport().unwrap();
        assert_eq!(t.card_generation(), 2);
        let w = shared.world();
        assert!(w.sent.is_empty());
        assert_eq!(w.connects, 2);
        assert_eq!(w.closes, vec![false]);
    }

    #[test]
    fn short_response_is_a_protocol_error_and_keeps_the_handle() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        m.connect(None).unwrap();
        shared.script(&["90", "9000"]);
        let mut t = m.transport().unwrap();
        let err = t.transmit(&[0x90, 0x60, 0x00, 0x00, 0x00]).unwrap_err();
        assert_eq!(err.code(), "protocol");
        assert_eq!(
            t.transmit(&[0x90, 0x60, 0x00, 0x00, 0x00]).unwrap().sw(),
            0x9000
        );
        assert!(reader_err(Err::<(), _>(map_pcsc_error(pcsc::Error::Timeout))).contains("in time"));
    }

    #[test]
    fn empty_apdu_is_rejected() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        m.connect(None).unwrap();
        let err = m.transport().unwrap().transmit(&[]).unwrap_err();
        assert_eq!(err.code(), "input");
        assert!(shared.world().sent.is_empty());
    }

    #[test]
    fn get_uid_and_ats_use_pseudo_apdus_and_tolerate_unsupported() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        let log = capture(&mut m);
        m.connect(None).unwrap();
        shared.script(&["04A1B2C3D4E5F6 9000", "6A81", "0675778102 80 9000", "6E00"]);
        assert_eq!(
            m.get_uid().unwrap(),
            Some(hex::decode("04A1B2C3D4E5F6").unwrap())
        );
        assert_eq!(m.get_uid().unwrap(), None);
        assert_eq!(
            m.get_ats().unwrap(),
            Some(hex::decode("067577810280").unwrap())
        );
        assert_eq!(m.get_ats().unwrap(), None);
        let sent = shared.world().sent.clone();
        assert_eq!(sent[0], APDU_GET_UID);
        assert_eq!(sent[2], APDU_GET_ATS);
        assert_eq!(lock(&log)[0].label.as_deref(), Some("GET DATA (UID)"));
    }

    #[test]
    fn disconnect_resets_tag_and_clears_selection() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let mut m = manager(&shared);
        m.connect(None).unwrap();
        let s = m.disconnect().unwrap();
        assert_eq!(s.connected, None);
        assert_eq!(s.readers, vec![info(PICC, true)]);
        assert_eq!(shared.world().closes, vec![true]);
        assert!(reader_err(m.transport().map(|_| ())).starts_with("No reader connected"));
    }

    #[test]
    fn manager_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<ReaderManager>();
    }

    // ---- monitor ----

    /// Replays scripted snapshots; sets `stop` once the script is exhausted.
    /// After the script, either repeats `steady` forever or sets `stop`.
    struct ScriptedWatcher {
        script: VecDeque<Result<Vec<ReaderInfo>, pcsc::Error>>,
        stop: Option<Arc<AtomicBool>>,
        steady: Option<Vec<ReaderInfo>>,
    }

    impl ScriptedWatcher {
        fn new(
            script: Vec<Result<Vec<ReaderInfo>, pcsc::Error>>,
            stop: Option<Arc<AtomicBool>>,
        ) -> Self {
            ScriptedWatcher {
                script: script.into(),
                stop,
                steady: None,
            }
        }
    }

    impl StatusWatcher for ScriptedWatcher {
        fn wait(&mut self, _timeout: Duration) -> Result<Vec<ReaderInfo>, pcsc::Error> {
            if let Some(r) = self.script.pop_front() {
                return r;
            }
            if let Some(stop) = &self.stop {
                stop.store(true, Ordering::Release);
            }
            std::thread::sleep(Duration::from_millis(1));
            Ok(self.steady.clone().unwrap_or_default())
        }
    }

    fn run_script(
        script: Vec<Result<Vec<ReaderInfo>, pcsc::Error>>,
        selected: Option<&str>,
    ) -> Vec<ReaderStatus> {
        let stop = Arc::new(AtomicBool::new(false));
        let mut watcher = ScriptedWatcher::new(script, Some(Arc::clone(&stop)));
        let selected = Mutex::new(selected.map(str::to_owned));
        let out = Mutex::new(Vec::new());
        run_monitor(
            &mut watcher,
            &selected,
            &stop,
            Duration::from_millis(1),
            &|s| lock(&out).push(s),
        );
        out.into_inner().unwrap()
    }

    #[test]
    fn monitor_emits_initial_status_and_only_changes() {
        let out = run_script(
            vec![
                Ok(vec![info(PICC, false)]),
                Ok(vec![info(PICC, false)]),
                Ok(vec![info(PICC, true)]),
                Ok(vec![info(PICC, true)]),
                Ok(vec![]),
            ],
            Some(PICC),
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].connected.as_deref(), Some(PICC));
        assert!(!out[0].card_present);
        assert!(out[1].card_present);
        assert_eq!(out[1].atr.as_deref(), Some("3B818001"));
        assert_eq!(out[2], ReaderStatus::default());
    }

    #[test]
    fn monitor_treats_missing_service_as_no_reader_and_skips_other_errors() {
        let out = run_script(
            vec![
                Ok(vec![info(PICC, true)]),
                Err(pcsc::Error::UnknownError),
                Ok(vec![info(PICC, true)]),
                Err(pcsc::Error::NoService),
                Ok(vec![info(SAM, false), info(PICC, false)]),
            ],
            Some(PICC),
        );
        assert_eq!(out.len(), 3);
        assert_eq!(out[1], ReaderStatus::default());
        assert_eq!(out[2].readers.len(), 2);
        assert_eq!(out[2].connected.as_deref(), Some(PICC));
    }

    #[test]
    fn spawned_monitor_reports_selection_changes_and_stops() {
        let shared = Shared::with_readers(&[(PICC, true)]);
        let factory: WatcherFactory = Arc::new(|| {
            let mut w = ScriptedWatcher::new(Vec::new(), None);
            w.steady = Some(vec![info(PICC, true)]);
            Box::new(w) as Box<dyn StatusWatcher>
        });
        let mut m = ReaderManager::with_backend(Box::new(FakeApi(shared.clone())), factory);
        let (tx, rx) = mpsc::channel();
        let handle = m
            .spawn_monitor(move |s| {
                let _ = tx.send(s);
            })
            .unwrap();
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(first.connected, None);
        m.connect(None).unwrap();
        let second = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(second.connected.as_deref(), Some(PICC));
        assert!(handle.is_running());
        handle.stop();
        // The monitor never touched the card.
        assert!(shared.world().sent.is_empty());
    }
}
