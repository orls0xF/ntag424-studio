//! Encrypted key vault (see `docs/ARCHITECTURE.md`, "Vault file format").
//!
//! The vault is a single JSON envelope on disk:
//!
//! ```json
//! { "format": "ntag424-vault", "version": 1,
//!   "kdf": { "alg": "argon2id", "mKiB": 65536, "t": 3, "p": 1, "salt": "<hex 16>" },
//!   "cipher": { "alg": "aes-256-gcm", "nonce": "<hex 12>" },
//!   "ciphertext": "<hex>" }
//! ```
//!
//! * The 32-byte encryption key is derived from the password with Argon2id
//!   (v1.3) using the parameters and salt stored in the `kdf` header.
//! * The plaintext (a JSON document with the tag entries and their key history)
//!   is sealed with AES-256-GCM. A fresh random 12-byte nonce is used on every
//!   save. The additional authenticated data is the canonical serialisation of
//!   the envelope header (see [`header_aad`]), so any change to the header is
//!   detected as tampering.
//! * Saves are atomic: the new envelope goes to a temporary file in the same
//!   directory, is fsynced and then renamed over the vault. The previous file
//!   is kept as `<file>.bak`. On unix every file is created with mode `0600`.
//!
//! While unlocked, [`Vault`] keeps the derived key and the plaintext model in
//! zeroizing buffers; [`Vault::lock`] (and the 15 minute idle auto-lock, which
//! is checked on every call and by a periodic task in the command layer) wipes
//! them. The password itself is never stored.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use argon2::{Algorithm, Argon2, Block, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::error::{AppError, AppResult};

/// Value of the envelope `format` field.
pub const VAULT_FORMAT: &str = "ntag424-vault";
/// Current envelope version.
pub const VAULT_VERSION: u32 = 1;
/// Idle time after which an unlocked vault locks itself.
pub const AUTO_LOCK_MINUTES: u32 = 15;
/// Highest key number on an NTAG 424 DNA application.
pub const MAX_KEY_NO: u8 = 4;

const KDF_ALG: &str = "argon2id";
const CIPHER_ALG: &str = "aes-256-gcm";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
/// Upper bound on the size of a vault file we are willing to read.
const MAX_VAULT_FILE_BYTES: u64 = 64 * 1024 * 1024;
const SETTINGS_FILE: &str = "settings.json";
const SETTINGS_LAST_VAULT_KEY: &str = "lastVaultPath";

const MSG_WRONG_PASSWORD: &str = "Wrong password or damaged vault";
const MSG_LOCKED: &str = "Vault is locked";

// ---------------------------------------------------------------------------
// Public types crossing to the UI
// ---------------------------------------------------------------------------

/// Lifecycle status of a key stored in the vault.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyStatus {
    /// The key believed to be on the tag right now.
    Active,
    /// Saved before a `ChangeKey`, not yet proven on the tag.
    Pending,
    /// Replaced by a newer active key; kept for history.
    Retired,
}

/// Metadata of one stored key (never contains key bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultKeyMeta {
    /// Stable identifier of this record inside its entry, used to reveal or
    /// use a specific record (for example a pending key after a failed change).
    pub id: String,
    /// Key slot on the tag (0..=4).
    pub key_no: u8,
    /// Key version written together with the key.
    pub version: u8,
    /// Lifecycle status.
    pub status: KeyStatus,
    /// Creation time, ISO 8601 UTC.
    pub created_at: String,
    /// Free text note.
    pub note: Option<String>,
}

/// One tag in the vault, as shown to the UI (never contains key bytes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultEntry {
    /// Tag UID, uppercase hex.
    pub uid: String,
    /// User label.
    pub label: String,
    /// User notes.
    pub notes: String,
    /// Creation time, ISO 8601 UTC.
    pub created_at: String,
    /// Last modification time, ISO 8601 UTC.
    pub updated_at: String,
    /// Key history, oldest first.
    pub keys: Vec<VaultKeyMeta>,
}

/// Vault status for the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    /// Path of the current (or last used) vault file.
    pub path: Option<String>,
    /// Whether a file exists at `path`.
    pub exists: bool,
    /// Whether the vault is unlocked.
    pub unlocked: bool,
    /// Number of tag entries (0 while locked).
    pub entry_count: usize,
    /// Idle minutes before auto-lock.
    pub auto_lock_minutes: u32,
}

// ---------------------------------------------------------------------------
// Clock
// ---------------------------------------------------------------------------

/// Time source used by the vault: a monotonic clock for idle tracking and a
/// wall clock for timestamps.
pub trait Clock: Send + Sync {
    /// Monotonic time, used for the idle auto-lock.
    fn instant(&self) -> Instant;
    /// Wall-clock time, used for `createdAt` / `updatedAt`.
    fn wall(&self) -> SystemTime;
}

/// The real system clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn instant(&self) -> Instant {
        Instant::now()
    }
    fn wall(&self) -> SystemTime {
        SystemTime::now()
    }
}

// ---------------------------------------------------------------------------
// Plaintext model (holds key bytes; never leaves this module)
// ---------------------------------------------------------------------------

#[derive(Clone, Default, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct VaultData {
    entries: Vec<StoredEntry>,
}

#[derive(Clone, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "camelCase")]
struct StoredEntry {
    uid: String,
    label: String,
    notes: String,
    created_at: String,
    updated_at: String,
    keys: Vec<StoredKey>,
}

#[derive(Clone, Serialize, Deserialize, Zeroize)]
#[serde(rename_all = "camelCase")]
struct StoredKey {
    /// Record id (random hex; `legacy-<index>` for files written before ids existed).
    #[serde(default)]
    id: String,
    key_no: u8,
    key_hex: String,
    version: u8,
    #[zeroize(skip)]
    status: KeyStatus,
    created_at: String,
    note: Option<String>,
}

impl fmt::Debug for VaultData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VaultData")
            .field("entries", &self.entries)
            .finish()
    }
}

impl fmt::Debug for StoredEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredEntry")
            .field("uid", &self.uid)
            .field("label", &self.label)
            .field("keys", &self.keys)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for StoredKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredKey")
            .field("id", &self.id)
            .field("key_no", &self.key_no)
            .field("key_hex", &"<redacted>")
            .field("version", &self.version)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl StoredKey {
    fn meta(&self) -> VaultKeyMeta {
        VaultKeyMeta {
            id: self.id.clone(),
            key_no: self.key_no,
            version: self.version,
            status: self.status,
            created_at: self.created_at.clone(),
            note: self.note.clone(),
        }
    }
}

impl StoredEntry {
    fn to_public(&self) -> VaultEntry {
        VaultEntry {
            uid: self.uid.clone(),
            label: self.label.clone(),
            notes: self.notes.clone(),
            created_at: self.created_at.clone(),
            updated_at: self.updated_at.clone(),
            keys: self.keys.iter().map(StoredKey::meta).collect(),
        }
    }

    /// Retires every active key of `key_no` except the record at `keep`.
    fn retire_active(&mut self, key_no: u8, keep: usize) {
        for (i, k) in self.keys.iter_mut().enumerate() {
            if i != keep && k.key_no == key_no && k.status == KeyStatus::Active {
                k.status = KeyStatus::Retired;
            }
        }
    }
}

impl VaultData {
    fn find(&self, uid: &str) -> Option<&StoredEntry> {
        self.entries.iter().find(|e| e.uid == uid)
    }

    /// Returns the entry for `uid`, creating an empty one if needed.
    fn find_or_create(&mut self, uid: &str, now: &str) -> &mut StoredEntry {
        let idx = match self.entries.iter().position(|e| e.uid == uid) {
            Some(i) => i,
            None => {
                self.entries.push(StoredEntry {
                    uid: uid.to_owned(),
                    label: String::new(),
                    notes: String::new(),
                    created_at: now.to_owned(),
                    updated_at: now.to_owned(),
                    keys: Vec::new(),
                });
                self.entries.len() - 1
            }
        };
        &mut self.entries[idx]
    }
}

// ---------------------------------------------------------------------------
// Envelope
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KdfHeader {
    alg: String,
    #[serde(rename = "mKiB")]
    m_kib: u32,
    t: u32,
    p: u32,
    salt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CipherHeader {
    alg: String,
    nonce: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    format: String,
    version: u32,
    kdf: KdfHeader,
    cipher: CipherHeader,
    ciphertext: String,
}

/// The envelope without its ciphertext; its compact JSON is the GCM AAD.
#[derive(Serialize)]
struct EnvelopeHeader<'a> {
    format: &'a str,
    version: u32,
    kdf: &'a KdfHeader,
    cipher: &'a CipherHeader,
}

/// Canonical serialisation of the envelope header used as AES-GCM AAD:
/// compact JSON (no whitespace) of `{format, version, kdf, cipher}` with the
/// fields in exactly that order, `kdf` as `{alg, mKiB, t, p, salt}` and
/// `cipher` as `{alg, nonce}`, string values exactly as stored in the file.
fn header_aad(env: &Envelope) -> AppResult<Vec<u8>> {
    let header = EnvelopeHeader {
        format: &env.format,
        version: env.version,
        kdf: &env.kdf,
        cipher: &env.cipher,
    };
    serde_json::to_vec(&header)
        .map_err(|e| AppError::Vault(format!("Cannot encode vault header: {e}")))
}

/// Argon2id cost parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KdfCost {
    m_kib: u32,
    t: u32,
    p: u32,
}

/// Cost used for every newly written vault (see ARCHITECTURE.md).
const PRODUCTION_KDF: KdfCost = KdfCost {
    m_kib: 65536,
    t: 3,
    p: 1,
};

impl KdfCost {
    /// Rejects absurd parameters read from a file (protects against a crafted
    /// file asking for gigabytes of memory or hours of CPU).
    fn validate(self) -> AppResult<Self> {
        let ok = (8..=1_048_576).contains(&self.m_kib)
            && (1..=16).contains(&self.t)
            && (1..=16).contains(&self.p)
            && self.m_kib >= 8 * self.p;
        if ok {
            Ok(self)
        } else {
            Err(AppError::Vault(
                "Unsupported key derivation parameters in vault file".into(),
            ))
        }
    }
}

/// Derives the 32-byte vault key from the password.
fn derive_key(
    password: &str,
    salt: &[u8; SALT_LEN],
    cost: KdfCost,
) -> AppResult<Zeroizing<[u8; KEY_LEN]>> {
    let params = Params::new(cost.m_kib, cost.t, cost.p, Some(KEY_LEN))
        .map_err(|_| AppError::Vault("Invalid key derivation parameters".into()))?;
    // Caller-owned working memory, wiped on drop: its last block yields the
    // derived key, and argon2 does not wipe its own allocation.
    let blocks_len = params.block_count();
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut blocks: Zeroizing<Vec<Block>> = Zeroizing::new(Vec::new());
    blocks
        .try_reserve_exact(blocks_len)
        .map_err(|_| AppError::Vault("Not enough memory for key derivation".into()))?;
    blocks.resize(blocks_len, Block::default());
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into_with_memory(
            password.as_bytes(),
            salt,
            key.as_mut(),
            blocks.as_mut_slice(),
        )
        .map_err(|_| AppError::Vault("Key derivation failed".into()))?;
    Ok(key)
}

/// Counts the bytes written to it (used to size the plaintext buffer).
struct CountingWriter(usize);

impl Write for CountingWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len();
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Serialises the plaintext model into a buffer sized up front, so it is never
/// reallocated: a growing `Vec` would free intermediate buffers holding key
/// hex without wiping them.
fn encode_plaintext(data: &VaultData) -> AppResult<Zeroizing<Vec<u8>>> {
    let err = |e: serde_json::Error| AppError::Vault(format!("Cannot encode vault content: {e}"));
    let mut counter = CountingWriter(0);
    serde_json::to_writer(&mut counter, data).map_err(err)?;
    let mut buf = Zeroizing::new(Vec::with_capacity(counter.0));
    serde_json::to_writer(&mut *buf, data).map_err(err)?;
    debug_assert_eq!(buf.len(), counter.0);
    Ok(buf)
}

/// Encrypts `data` into a complete envelope (fresh nonce) and returns the file bytes.
fn seal(
    key: &[u8; KEY_LEN],
    salt: &[u8; SALT_LEN],
    cost: KdfCost,
    data: &VaultData,
) -> AppResult<Vec<u8>> {
    let plaintext = encode_plaintext(data)?;
    let mut nonce = [0u8; NONCE_LEN];
    rand::fill(&mut nonce[..]);

    let mut env = Envelope {
        format: VAULT_FORMAT.to_owned(),
        version: VAULT_VERSION,
        kdf: KdfHeader {
            alg: KDF_ALG.to_owned(),
            m_kib: cost.m_kib,
            t: cost.t,
            p: cost.p,
            salt: hex::encode_upper(salt),
        },
        cipher: CipherHeader {
            alg: CIPHER_ALG.to_owned(),
            nonce: hex::encode_upper(nonce),
        },
        ciphertext: String::new(),
    };
    let aad = header_aad(&env)?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| AppError::Vault("Invalid vault key length".into()))?;
    let ct = cipher
        .encrypt(
            &Nonce::<Aes256Gcm>::from(nonce),
            Payload {
                msg: &plaintext,
                aad: &aad,
            },
        )
        .map_err(|_| AppError::Vault("Vault encryption failed".into()))?;
    env.ciphertext = hex::encode_upper(ct);

    let mut out = serde_json::to_vec_pretty(&env)
        .map_err(|e| AppError::Vault(format!("Cannot encode vault file: {e}")))?;
    out.push(b'\n');
    Ok(out)
}

/// A parsed and structurally validated envelope.
struct ParsedEnvelope {
    env: Envelope,
    salt: [u8; SALT_LEN],
    nonce: [u8; NONCE_LEN],
    cost: KdfCost,
    ciphertext: Vec<u8>,
}

fn parse_envelope(bytes: &[u8]) -> AppResult<ParsedEnvelope> {
    let invalid = || AppError::Vault("Not a valid vault file".into());
    let env: Envelope = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if env.format != VAULT_FORMAT {
        return Err(invalid());
    }
    if env.version != VAULT_VERSION {
        return Err(AppError::Vault(format!(
            "Unsupported vault version {}",
            env.version
        )));
    }
    if env.kdf.alg != KDF_ALG || env.cipher.alg != CIPHER_ALG {
        return Err(AppError::Vault("Unsupported vault algorithms".into()));
    }
    let salt: [u8; SALT_LEN] = decode_fixed(&env.kdf.salt).ok_or_else(invalid)?;
    let nonce: [u8; NONCE_LEN] = decode_fixed(&env.cipher.nonce).ok_or_else(invalid)?;
    let ciphertext = hex::decode(&env.ciphertext).map_err(|_| invalid())?;
    let cost = KdfCost {
        m_kib: env.kdf.m_kib,
        t: env.kdf.t,
        p: env.kdf.p,
    }
    .validate()?;
    Ok(ParsedEnvelope {
        env,
        salt,
        nonce,
        cost,
        ciphertext,
    })
}

fn decode_fixed<const N: usize>(s: &str) -> Option<[u8; N]> {
    hex::decode(s).ok()?.try_into().ok()
}

/// Decrypts and decodes the vault content with an already derived key.
fn unseal(parsed: &ParsedEnvelope, key: &[u8; KEY_LEN]) -> AppResult<VaultData> {
    let aad = header_aad(&parsed.env)?;
    let cipher = Aes256Gcm::new_from_slice(key)
        .map_err(|_| AppError::Vault("Invalid vault key length".into()))?;
    let plaintext = Zeroizing::new(
        cipher
            .decrypt(
                &Nonce::<Aes256Gcm>::from(parsed.nonce),
                Payload {
                    msg: &parsed.ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| AppError::Vault(MSG_WRONG_PASSWORD.into()))?,
    );
    serde_json::from_slice(&plaintext)
        .map_err(|_| AppError::Vault("Vault content is damaged".into()))
}

// ---------------------------------------------------------------------------
// Vault
// ---------------------------------------------------------------------------

/// State held while the vault is unlocked. Key and plaintext are wiped on drop.
struct Unlocked {
    path: PathBuf,
    key: Zeroizing<[u8; KEY_LEN]>,
    salt: [u8; SALT_LEN],
    cost: KdfCost,
    data: Zeroizing<VaultData>,
    last_activity: Instant,
}

/// The encrypted key vault.
///
/// A `Vault` is either locked (it may still remember the last used path) or
/// unlocked (it holds the derived key and the decrypted model in zeroizing
/// buffers). Every mutating call is written to disk before it returns; if the
/// write fails the in-memory state is left unchanged.
pub struct Vault {
    last_path: Option<PathBuf>,
    unlocked: Option<Unlocked>,
    clock: Arc<dyn Clock>,
    auto_lock: Option<Duration>,
    kdf_cost: KdfCost,
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Vault")
            .field("path", &self.last_path)
            .field("unlocked", &self.unlocked.is_some())
            .field(
                "entry_count",
                &self.unlocked.as_ref().map_or(0, |u| u.data.entries.len()),
            )
            .finish_non_exhaustive()
    }
}

impl Default for Vault {
    fn default() -> Self {
        Self::new()
    }
}

impl Vault {
    /// A locked vault using the system clock.
    pub fn new() -> Self {
        Self::with_clock(Arc::new(SystemClock))
    }

    /// A locked vault using the given clock.
    pub fn with_clock(clock: Arc<dyn Clock>) -> Self {
        Self {
            last_path: None,
            unlocked: None,
            clock,
            auto_lock: Some(Duration::from_secs(u64::from(AUTO_LOCK_MINUTES) * 60)),
            kdf_cost: PRODUCTION_KDF,
        }
    }

    /// A locked vault with a cheap Argon2id cost, for tests in other modules.
    #[cfg(test)]
    pub(crate) fn new_for_tests() -> Self {
        let mut v = Self::new();
        v.kdf_cost = KdfCost {
            m_kib: 64,
            t: 1,
            p: 1,
        };
        v
    }

    /// Remembers `path` as the vault to show in [`Vault::status`] while locked
    /// (e.g. the path loaded from `settings.json` at startup). Ignored while unlocked.
    pub fn set_last_path(&mut self, path: Option<PathBuf>) {
        if self.unlocked.is_none() {
            self.last_path = path;
        }
    }

    /// Path of the current or last used vault.
    pub fn path(&self) -> Option<&Path> {
        self.last_path.as_deref()
    }

    /// Whether the vault is unlocked (applies the idle auto-lock first).
    pub fn is_unlocked(&mut self) -> bool {
        self.enforce_auto_lock();
        self.unlocked.is_some()
    }

    /// Creates a new, empty vault at `path` and unlocks it.
    ///
    /// Fails if a file already exists at `path` or the password is empty. On success it replaces any vault that was unlocked.
    pub fn create(&mut self, path: &Path, password: &str) -> AppResult<VaultStatus> {
        check_password(password)?;
        if path.exists() {
            return Err(AppError::Vault("A file already exists at this path".into()));
        }
        let mut salt = [0u8; SALT_LEN];
        rand::fill(&mut salt[..]);
        let cost = self.kdf_cost;
        let key = derive_key(password, &salt, cost)?;
        let data = Zeroizing::new(VaultData::default());
        let bytes = seal(&key, &salt, cost, &data)?;
        atomic_write(path, &bytes, false)?;

        self.unlocked = Some(Unlocked {
            path: path.to_path_buf(),
            key,
            salt,
            cost,
            data,
            last_activity: self.clock.instant(),
        });
        self.last_path = Some(path.to_path_buf());
        Ok(self.status())
    }

    /// Opens and unlocks the vault at `path`.
    ///
    /// A wrong password, a modified header or a modified ciphertext all fail
    /// with `AppError::Vault("Wrong password or damaged vault")`. On failure the
    /// current state is left unchanged.
    pub fn open(&mut self, path: &Path, password: &str) -> AppResult<VaultStatus> {
        let bytes = read_limited(path)?;
        let parsed = parse_envelope(&bytes)?;
        let key = derive_key(password, &parsed.salt, parsed.cost)?;
        let data = Zeroizing::new(unseal(&parsed, &key)?);
        let data = normalise_loaded(data)?;

        self.unlocked = Some(Unlocked {
            path: path.to_path_buf(),
            key,
            salt: parsed.salt,
            cost: parsed.cost,
            data,
            last_activity: self.clock.instant(),
        });
        self.last_path = Some(path.to_path_buf());
        Ok(self.status())
    }

    /// Locks the vault, wiping the derived key and the plaintext.
    pub fn lock(&mut self) -> VaultStatus {
        self.unlocked = None;
        self.status()
    }

    /// Current status. Applies the idle auto-lock but does not count as activity.
    pub fn status(&mut self) -> VaultStatus {
        self.enforce_auto_lock();
        let path = self.last_path.as_ref();
        VaultStatus {
            path: path.map(|p| p.to_string_lossy().into_owned()),
            exists: path.is_some_and(|p| p.is_file()),
            unlocked: self.unlocked.is_some(),
            entry_count: self.unlocked.as_ref().map_or(0, |u| u.data.entries.len()),
            auto_lock_minutes: self.auto_lock_minutes(),
        }
    }

    /// Idle auto-lock in minutes; 0 = never.
    pub fn auto_lock_minutes(&self) -> u32 {
        self.auto_lock
            .map_or(0, |d| u32::try_from(d.as_secs() / 60).unwrap_or(u32::MAX))
    }

    /// Sets the idle auto-lock in minutes; 0 = never.
    pub fn set_auto_lock_minutes(&mut self, minutes: u32) {
        self.auto_lock = (minutes > 0).then(|| Duration::from_secs(u64::from(minutes) * 60));
    }

    /// Locks the vault if it has been idle for the auto-lock time (default [`AUTO_LOCK_MINUTES`]).
    /// Returns `true` if this call locked it (useful for a UI timer/event).
    pub fn enforce_auto_lock(&mut self) -> bool {
        let expired = self.auto_lock.is_some_and(|limit| {
            self.unlocked.as_ref().is_some_and(|u| {
                self.clock
                    .instant()
                    .saturating_duration_since(u.last_activity)
                    >= limit
            })
        });
        if expired {
            self.unlocked = None;
        }
        expired
    }

    /// Records user activity, postponing the auto-lock. Fails if locked
    /// (including when the idle timeout has already expired).
    pub fn touch(&mut self) -> AppResult<()> {
        self.active().map(|_| ())
    }

    /// All entries, sorted by UID, without key bytes.
    pub fn list(&mut self) -> AppResult<Vec<VaultEntry>> {
        let u = self.active()?;
        let mut out: Vec<VaultEntry> = u.data.entries.iter().map(StoredEntry::to_public).collect();
        out.sort_by(|a, b| a.uid.cmp(&b.uid));
        Ok(out)
    }

    /// One entry, without key bytes.
    pub fn entry(&mut self, uid: &str) -> AppResult<Option<VaultEntry>> {
        let uid = normalise_uid(uid)?;
        let u = self.active()?;
        Ok(u.data.find(&uid).map(StoredEntry::to_public))
    }

    /// Returns the key for `uid` / `key_no` as uppercase hex: the active key,
    /// otherwise the newest pending key. Use [`Vault::reveal`] with a record
    /// id to reach any other record (a newer pending key, a retired key).
    pub fn reveal_key(&mut self, uid: &str, key_no: u8) -> AppResult<Zeroizing<String>> {
        self.reveal(uid, key_no, None)
    }

    /// Returns one key record as uppercase hex: the record with `id` when
    /// given (any status), otherwise the default record of
    /// [`Vault::reveal_key`].
    pub fn reveal(
        &mut self,
        uid: &str,
        key_no: u8,
        id: Option<&str>,
    ) -> AppResult<Zeroizing<String>> {
        let uid = normalise_uid(uid)?;
        check_key_no(key_no)?;
        let u = self.active()?;
        let entry = u
            .data
            .find(&uid)
            .ok_or_else(|| AppError::Vault(format!("No vault entry for UID {uid}")))?;
        let key = match id {
            Some(id) => entry
                .keys
                .iter()
                .find(|k| k.key_no == key_no && k.id == id)
                .ok_or_else(|| {
                    AppError::Vault(format!(
                        "Key record {id} of key {key_no} is not in the vault entry for UID {uid}"
                    ))
                })?,
            None => {
                let slot = || entry.keys.iter().rev().filter(|k| k.key_no == key_no);
                slot()
                    .find(|k| k.status == KeyStatus::Active)
                    .or_else(|| slot().find(|k| k.status == KeyStatus::Pending))
                    .ok_or_else(|| {
                        AppError::Vault(format!(
                            "No active or pending key {key_no} stored for UID {uid}"
                        ))
                    })?
            }
        };
        Ok(Zeroizing::new(key.key_hex.clone()))
    }

    /// Same as [`Vault::reveal`], decoded to 16 bytes (for authentication).
    pub fn reveal_key_bytes(
        &mut self,
        uid: &str,
        key_no: u8,
        id: Option<&str>,
    ) -> AppResult<Zeroizing<[u8; 16]>> {
        let hex_key = self.reveal(uid, key_no, id)?;
        let mut out = Zeroizing::new([0u8; 16]);
        hex::decode_to_slice(hex_key.as_bytes(), out.as_mut())
            .map_err(|_| AppError::Vault("Stored key is damaged".into()))?;
        Ok(out)
    }

    /// Adds a key record to the history of `uid` / `key_no` (creating the
    /// entry if needed) and saves. Storing an `Active` key retires the
    /// previously active key of the same slot.
    pub fn put_key(
        &mut self,
        uid: &str,
        key_no: u8,
        key_hex: &str,
        version: u8,
        status: KeyStatus,
        note: Option<String>,
    ) -> AppResult<VaultEntry> {
        let uid = normalise_uid(uid)?;
        check_key_no(key_no)?;
        let key_hex = normalise_key_hex(key_hex)?;
        let note = note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
        self.mutate(|data, now| {
            let entry = data.find_or_create(&uid, now);
            entry.keys.push(StoredKey {
                id: new_record_id(),
                key_no,
                key_hex: key_hex.as_str().to_owned(),
                version,
                status,
                created_at: now.to_owned(),
                note,
            });
            if status == KeyStatus::Active {
                let keep = entry.keys.len() - 1;
                entry.retire_active(key_no, keep);
            }
            entry.updated_at = now.to_owned();
            Ok(entry.to_public())
        })
    }

    /// Key-change step 1: saves the new key as `Pending` before `ChangeKey` is sent.
    pub fn mark_pending(
        &mut self,
        uid: &str,
        key_no: u8,
        key_hex: &str,
        version: u8,
        note: Option<String>,
    ) -> AppResult<VaultEntry> {
        self.put_key(uid, key_no, key_hex, version, KeyStatus::Pending, note)
    }

    /// Key-change step 2: after the tag accepted the key and authentication
    /// with it succeeded, marks the newest record of that slot holding
    /// `key_hex` as `Active` and retires the previous active key. Does nothing
    /// (and does not save) if that record is already active.
    pub fn mark_active(&mut self, uid: &str, key_no: u8, key_hex: &str) -> AppResult<VaultEntry> {
        let uid = normalise_uid(uid)?;
        check_key_no(key_no)?;
        let key_hex = normalise_key_hex(key_hex)?;
        let already_active = {
            let u = self.active()?;
            let entry = u
                .data
                .find(&uid)
                .ok_or_else(|| AppError::Vault(format!("No vault entry for UID {uid}")))?;
            match newest_matching(entry, key_no, &key_hex) {
                Some(i) => entry.keys[i].status == KeyStatus::Active,
                None => {
                    return Err(AppError::Vault(format!(
                        "Key {key_no} for UID {uid} is not in the vault"
                    )));
                }
            }
        };
        if already_active {
            return self
                .entry(&uid)?
                .ok_or_else(|| AppError::Vault("Vault entry disappeared".into()));
        }
        self.mutate(|data, now| {
            let entry = data.find_or_create(&uid, now);
            let idx = newest_matching(entry, key_no, &key_hex).ok_or_else(|| {
                AppError::Vault(format!("Key {key_no} for UID {uid} is not in the vault"))
            })?;
            entry.keys[idx].status = KeyStatus::Active;
            entry.retire_active(key_no, idx);
            entry.updated_at = now.to_owned();
            Ok(entry.to_public())
        })
    }

    /// Sets the status of the record `id` of `uid` / `key_no` and saves.
    ///
    /// Setting `Active` retires the other active records of that slot; use it
    /// to promote a pending key once it has been proven on the tag (for
    /// example after a key change whose verification failed). Does nothing
    /// (and does not save) when the record already has that status.
    pub fn set_key_status(
        &mut self,
        uid: &str,
        key_no: u8,
        id: &str,
        status: KeyStatus,
    ) -> AppResult<VaultEntry> {
        let uid = normalise_uid(uid)?;
        check_key_no(key_no)?;
        let missing = || {
            AppError::Vault(format!(
                "Key record {id} of key {key_no} is not in the vault entry for UID {uid}"
            ))
        };
        let unchanged = {
            let u = self.active()?;
            let entry = u.data.find(&uid).ok_or_else(missing)?;
            let k = entry
                .keys
                .iter()
                .find(|k| k.key_no == key_no && k.id == id)
                .ok_or_else(missing)?;
            k.status == status
        };
        if unchanged {
            return self
                .entry(&uid)?
                .ok_or_else(|| AppError::Vault("Vault entry disappeared".into()));
        }
        self.mutate(|data, now| {
            let entry = data.find_or_create(&uid, now);
            let idx = entry
                .keys
                .iter()
                .position(|k| k.key_no == key_no && k.id == id)
                .ok_or_else(missing)?;
            entry.keys[idx].status = status;
            if status == KeyStatus::Active {
                entry.retire_active(key_no, idx);
            }
            entry.updated_at = now.to_owned();
            Ok(entry.to_public())
        })
    }

    /// Sets the label and notes of `uid` (creating the entry if needed) and saves.
    pub fn set_label(&mut self, uid: &str, label: &str, notes: &str) -> AppResult<VaultEntry> {
        let uid = normalise_uid(uid)?;
        let label = label.trim().to_owned();
        let notes = notes.to_owned();
        self.mutate(|data, now| {
            let entry = data.find_or_create(&uid, now);
            entry.label = label;
            entry.notes = notes;
            entry.updated_at = now.to_owned();
            Ok(entry.to_public())
        })
    }

    /// Re-encrypts the vault under `new_password` with a fresh salt.
    ///
    /// The `.bak` copy next to the vault is replaced with the re-encrypted
    /// file too, so no copy that opens with the old (possibly leaked)
    /// password is left there. Backups made earlier with
    /// [`Vault::backup`] still use the old password.
    pub fn change_password(
        &mut self,
        old_password: &str,
        new_password: &str,
    ) -> AppResult<VaultStatus> {
        check_password(new_password)?;
        let cost = self.kdf_cost;
        let u = self.active()?;
        let old_key = derive_key(old_password, &u.salt, u.cost)?;
        if !ct_eq(old_key.as_ref(), u.key.as_ref()) {
            return Err(AppError::Vault("Current password is wrong".into()));
        }
        let mut salt = [0u8; SALT_LEN];
        rand::fill(&mut salt[..]);
        let key = derive_key(new_password, &salt, cost)?;
        let bytes = seal(&key, &salt, cost, &u.data)?;
        atomic_write(&u.path, &bytes, false)?;
        u.key = key;
        u.salt = salt;
        u.cost = cost;
        let bak = bak_path(&u.path);
        if bak.exists() && atomic_write(&bak, &bytes, false).is_err() {
            let _ = fs::remove_file(&bak);
            if bak.exists() {
                return Err(AppError::Io(format!(
                    "The password was changed, but {} still holds the previous vault, which opens with the old password. Delete that file.",
                    bak.display()
                )));
            }
        }
        Ok(self.status())
    }

    /// Writes an encrypted copy of the current vault (same password) to `dest`.
    ///
    /// The path comes from the UI, so as a defence in depth an existing file is
    /// only replaced when it is itself a vault file.
    pub fn backup(&mut self, dest: &Path) -> AppResult<()> {
        let u = self.active()?;
        if same_file(dest, &u.path) || same_file(dest, &bak_path(&u.path)) {
            return Err(AppError::input(
                "The backup must be written to a different file",
            ));
        }
        if dest.exists() {
            let is_vault = read_limited(dest)
                .ok()
                .is_some_and(|b| parse_envelope(&b).is_ok());
            if !is_vault {
                return Err(AppError::input(
                    "The backup destination exists and is not a vault file: choose a new file name",
                ));
            }
        }
        let bytes = seal(&u.key, &u.salt, u.cost, &u.data)?;
        atomic_write(dest, &bytes, false)
    }

    // ----- internals -----

    /// Returns the unlocked state after applying the auto-lock, and records activity.
    fn active(&mut self) -> AppResult<&mut Unlocked> {
        self.enforce_auto_lock();
        let now = self.clock.instant();
        let u = self
            .unlocked
            .as_mut()
            .ok_or_else(|| AppError::Vault(MSG_LOCKED.into()))?;
        u.last_activity = now;
        Ok(u)
    }

    /// Applies `f` to a copy of the model, saves it, and only then commits it.
    fn mutate<R>(&mut self, f: impl FnOnce(&mut VaultData, &str) -> AppResult<R>) -> AppResult<R> {
        let now = iso8601(self.clock.wall());
        let u = self.active()?;
        let mut next = Zeroizing::new((*u.data).clone());
        let out = f(&mut next, &now)?;
        let bytes = seal(&u.key, &u.salt, u.cost, &next)?;
        atomic_write(&u.path, &bytes, true)?;
        u.data = next;
        Ok(out)
    }
}

/// A fresh random record id (16 uppercase hex characters).
fn new_record_id() -> String {
    let mut b = [0u8; 8];
    rand::fill(&mut b[..]);
    hex::encode_upper(b)
}

fn newest_matching(entry: &StoredEntry, key_no: u8, key_hex: &str) -> Option<usize> {
    entry
        .keys
        .iter()
        .rposition(|k| k.key_no == key_no && ct_eq(k.key_hex.as_bytes(), key_hex.as_bytes()))
}

/// Normalises UIDs and key hex of a freshly decrypted model.
fn normalise_loaded(mut data: Zeroizing<VaultData>) -> AppResult<Zeroizing<VaultData>> {
    let damaged = || AppError::Vault("Vault content is damaged".into());
    for e in data.entries.iter_mut() {
        e.uid = normalise_uid(&e.uid).map_err(|_| damaged())?;
        let mut seen = std::collections::HashSet::new();
        for (i, k) in e.keys.iter_mut().enumerate() {
            if k.key_no > MAX_KEY_NO {
                return Err(damaged());
            }
            // Records are only ever appended, so the index is a stable id
            // for files written before ids existed.
            if k.id.is_empty() {
                k.id = format!("legacy-{i}");
            }
            if !seen.insert(k.id.clone()) {
                return Err(damaged());
            }
            let norm = normalise_key_hex(&k.key_hex).map_err(|_| damaged())?;
            k.key_hex.zeroize();
            k.key_hex = norm.as_str().to_owned();
        }
    }
    Ok(data)
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn check_password(password: &str) -> AppResult<()> {
    if password.is_empty() {
        return Err(AppError::input("The password must not be empty"));
    }
    Ok(())
}

fn check_key_no(key_no: u8) -> AppResult<()> {
    if key_no > MAX_KEY_NO {
        return Err(AppError::input(format!(
            "Key number must be 0 to {MAX_KEY_NO}"
        )));
    }
    Ok(())
}

/// Normalises a UID to uppercase hex: whitespace and `:` / `-` separators are
/// removed; 4 to 10 bytes are accepted.
pub fn normalise_uid(uid: &str) -> AppResult<String> {
    let clean: String = uid
        .chars()
        .filter(|c| !c.is_whitespace() && *c != ':' && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    let ok = clean.len().is_multiple_of(2)
        && (8..=20).contains(&clean.len())
        && clean.bytes().all(|b| b.is_ascii_hexdigit());
    if !ok {
        return Err(AppError::input("The UID must be 4 to 10 bytes of hex"));
    }
    Ok(clean)
}

/// Normalises a 16-byte AES key given as hex (whitespace allowed) to
/// uppercase hex. The error message never echoes the input.
fn normalise_key_hex(key_hex: &str) -> AppResult<Zeroizing<String>> {
    let mut clean = Zeroizing::new(String::with_capacity(32));
    for c in key_hex.chars().filter(|c| !c.is_whitespace()) {
        clean.push(c.to_ascii_uppercase());
    }
    if clean.len() != 32 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::input(
            "The key must be 32 hex characters (16 bytes)",
        ));
    }
    Ok(clean)
}

/// Constant-time equality for equal-length secrets.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

// ---------------------------------------------------------------------------
// Time formatting
// ---------------------------------------------------------------------------

/// Formats a wall-clock time as ISO 8601 UTC with second precision
/// (`YYYY-MM-DDTHH:MM:SSZ`). Times before 1970 are clamped to the epoch.
fn iso8601(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX / 2))
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    // Days to civil date (H. Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

// ---------------------------------------------------------------------------
// File helpers
// ---------------------------------------------------------------------------

/// `<file>.bak` next to `path`.
fn bak_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".bak");
    path.with_file_name(name)
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn read_limited(path: &Path) -> AppResult<Vec<u8>> {
    let file = File::open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => AppError::Vault("Vault file not found".into()),
        _ => AppError::Io(format!("Cannot read vault file: {e}")),
    })?;
    let mut bytes = Vec::new();
    file.take(MAX_VAULT_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_VAULT_FILE_BYTES {
        return Err(AppError::Vault("Not a valid vault file".into()));
    }
    Ok(bytes)
}

/// Creates a new file that only the owner can read and write.
fn create_private(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

fn temp_sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut rnd = [0u8; 6];
    rand::fill(&mut rnd[..]);
    path.with_file_name(format!(
        ".{name}.{tag}-{}-{}",
        std::process::id(),
        hex::encode(rnd)
    ))
}

/// Fsyncs the directory containing `path` so a rename is durable (unix only).
fn sync_parent(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        if let Ok(d) = File::open(dir) {
            // Best effort: some filesystems do not support syncing directories.
            let _ = d.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Writes `bytes` to `path` atomically: temp file in the same directory,
/// fsync, rename. With `keep_bak`, an existing file is first copied to
/// `<file>.bak` (itself replaced atomically).
fn atomic_write(path: &Path, bytes: &[u8], keep_bak: bool) -> AppResult<()> {
    let io_err = |what: &str, e: std::io::Error| AppError::Io(format!("{what}: {e}"));

    if keep_bak && path.is_file() {
        let bak = bak_path(path);
        let tmp = temp_sibling(path, "bak");
        let res = (|| -> std::io::Result<()> {
            let mut src = File::open(path)?;
            let mut dst = create_private(&tmp)?;
            std::io::copy(&mut src, &mut dst)?;
            dst.sync_all()?;
            drop(dst);
            fs::rename(&tmp, &bak)
        })();
        if let Err(e) = res {
            let _ = fs::remove_file(&tmp);
            return Err(io_err("Cannot write the vault backup copy", e));
        }
    }

    let tmp = temp_sibling(path, "tmp");
    let res = (|| -> std::io::Result<()> {
        let mut f = create_private(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(io_err("Cannot write the vault file", e));
    }
    sync_parent(path);
    Ok(())
}

// ---------------------------------------------------------------------------
// settings.json (last vault path only)
// ---------------------------------------------------------------------------

/// Reads the last used vault path from `<config_dir>/settings.json`.
/// Returns `None` if the file is missing, unreadable or has no path.
pub fn load_last_vault_path(config_dir: &Path) -> Option<PathBuf> {
    let bytes = fs::read(config_dir.join(SETTINGS_FILE)).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let path = value.get(SETTINGS_LAST_VAULT_KEY)?.as_str()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Stores `path` as the last used vault in `<config_dir>/settings.json`,
/// creating the directory if needed and keeping any other settings keys.
/// Only the path is stored, never a password.
pub fn save_last_vault_path(config_dir: &Path, path: &Path) -> AppResult<()> {
    fs::create_dir_all(config_dir)?;
    let file = config_dir.join(SETTINGS_FILE);
    let mut value = fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            SETTINGS_LAST_VAULT_KEY.to_owned(),
            serde_json::Value::String(path.to_string_lossy().into_owned()),
        );
    }
    let mut bytes = serde_json::to_vec_pretty(&value)
        .map_err(|e| AppError::Io(format!("Cannot encode settings: {e}")))?;
    bytes.push(b'\n');
    atomic_write(&file, &bytes, false)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Cheap Argon2id cost so tests run fast in debug builds.
    const TEST_KDF: KdfCost = KdfCost {
        m_kib: 64,
        t: 1,
        p: 1,
    };
    const PW: &str = "correct horse battery";
    const UID: &str = "04A1B2C3D4E5F6";
    const K1: &str = "00112233445566778899AABBCCDDEEFF";

    /// A unique temporary directory, removed on drop.
    struct TempDir(PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = std::env::temp_dir().join(format!(
                "ntag424-vault-test-{tag}-{}-{nanos}-{n}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            TempDir(dir)
        }
        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn test_vault() -> Vault {
        let mut v = Vault::new();
        v.kdf_cost = TEST_KDF;
        v
    }

    fn flip_hex_char(s: &mut String, idx: usize) {
        let c = s.as_bytes()[idx];
        let new = if c == b'0' { '1' } else { '0' };
        s.replace_range(idx..=idx, &new.to_string());
    }

    #[test]
    fn create_open_round_trip_with_production_params() {
        let dir = TempDir::new("roundtrip");
        let path = dir.file("vault.json");
        let mut v = Vault::new();
        let st = v.create(&path, PW).expect("create");
        assert!(st.unlocked && st.exists);
        assert_eq!(st.entry_count, 0);
        assert_eq!(st.auto_lock_minutes, 15);
        v.put_key(UID, 0, K1, 1, KeyStatus::Active, Some("factory".into()))
            .expect("put");
        v.set_label(UID, "Demo tag", "on the desk").expect("label");

        // Header written exactly as specified.
        let env: serde_json::Value =
            serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");
        assert_eq!(env["format"], "ntag424-vault");
        assert_eq!(env["version"], 1);
        assert_eq!(env["kdf"]["alg"], "argon2id");
        assert_eq!(env["kdf"]["mKiB"], 65536);
        assert_eq!(env["kdf"]["t"], 3);
        assert_eq!(env["kdf"]["p"], 1);
        assert_eq!(env["kdf"]["salt"].as_str().map(str::len), Some(32));
        assert_eq!(env["cipher"]["alg"], "aes-256-gcm");
        assert_eq!(env["cipher"]["nonce"].as_str().map(str::len), Some(24));
        assert!(!fs::read_to_string(&path).expect("read").contains(K1));

        v.lock();
        let mut v2 = Vault::new();
        let st = v2.open(&path, PW).expect("open");
        assert!(st.unlocked);
        assert_eq!(st.entry_count, 1);
        let list = v2.list().expect("list");
        assert_eq!(list[0].uid, UID);
        assert_eq!(list[0].label, "Demo tag");
        assert_eq!(list[0].notes, "on the desk");
        assert_eq!(list[0].keys[0].note.as_deref(), Some("factory"));
        assert_eq!(&*v2.reveal_key(UID, 0).expect("reveal"), K1);
    }

    #[test]
    fn wrong_password_is_rejected() {
        let dir = TempDir::new("wrongpw");
        let path = dir.file("v.json");
        test_vault().create(&path, PW).expect("create");
        let mut v = test_vault();
        let err = v.open(&path, "not the password").expect_err("must fail");
        assert!(
            matches!(&err, AppError::Vault(m) if m == "Wrong password or damaged vault"),
            "{err:?}"
        );
        assert!(!v.status().unlocked);
    }

    #[test]
    fn tampered_ciphertext_and_header_are_detected() {
        let dir = TempDir::new("tamper");
        let path = dir.file("v.json");
        let mut v = test_vault();
        v.create(&path, PW).expect("create");
        v.put_key(UID, 1, K1, 0, KeyStatus::Active, None)
            .expect("put");
        let original: Envelope =
            serde_json::from_slice(&fs::read(&path).expect("read")).expect("json");

        let expect_damaged = |env: &Envelope| {
            let p = dir.file("tampered.json");
            fs::write(&p, serde_json::to_vec(env).expect("encode")).expect("write");
            let err = test_vault().open(&p, PW).expect_err("must fail");
            assert!(
                matches!(&err, AppError::Vault(m) if m == MSG_WRONG_PASSWORD),
                "{err:?}"
            );
        };

        // Untampered copy opens.
        let p = dir.file("copy.json");
        fs::write(&p, serde_json::to_vec(&original).expect("encode")).expect("write");
        test_vault().open(&p, PW).expect("untampered copy opens");

        let mut env = original.clone();
        flip_hex_char(&mut env.ciphertext, 10);
        expect_damaged(&env);

        let mut env = original.clone();
        let last = env.ciphertext.len() - 1; // inside the GCM tag
        flip_hex_char(&mut env.ciphertext, last);
        expect_damaged(&env);

        let mut env = original.clone();
        flip_hex_char(&mut env.kdf.salt, 3);
        expect_damaged(&env);

        let mut env = original.clone();
        flip_hex_char(&mut env.cipher.nonce, 5);
        expect_damaged(&env);

        // Header bound through the AAD: with the right key, a header change
        // that does not affect key derivation still fails authentication.
        let parsed =
            parse_envelope(&serde_json::to_vec(&original).expect("encode")).expect("parse");
        let key = derive_key(PW, &parsed.salt, parsed.cost).expect("derive");
        unseal(&parsed, &key).expect("original unseals");
        let mut altered =
            parse_envelope(&serde_json::to_vec(&original).expect("encode")).expect("parse");
        altered.env.kdf.t += 1;
        assert!(unseal(&altered, &key).is_err());
        let mut altered =
            parse_envelope(&serde_json::to_vec(&original).expect("encode")).expect("parse");
        altered.env.kdf.salt = altered.env.kdf.salt.to_ascii_lowercase();
        assert!(unseal(&altered, &key).is_err());
    }
}
