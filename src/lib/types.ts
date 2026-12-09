// Contract types shared with the Rust side (serde camelCase). Keep in sync with
// docs/ARCHITECTURE.md and the Rust structs. Hex = uppercase, no spaces.

export type Hex = string;

export interface AppError {
  code: 'card' | 'protocol' | 'reader' | 'vault' | 'input' | 'confirmation_required' | 'io';
  message: string;
  sw: number | null;
}

// ---------- reader ----------
export interface ReaderInfo {
  name: string;
  cardPresent: boolean;
  atr: Hex | null;
}
export interface ReaderStatus {
  readers: ReaderInfo[];
  connected: string | null;
  cardPresent: boolean;
  atr: Hex | null;
}
export interface ApduLogEntry {
  id: number;
  timestampMs: number;
  direction: 'out' | 'in';
  hex: Hex;
  sw: number | null;
  label: string | null; // e.g. "AuthenticateEV2First 1/2"
  durationMs: number | null;
}

// ---------- tag ----------
export interface VersionInfo {
  vendorId: number;
  hwType: number;
  hwSubType: number;
  hwMajor: number;
  hwMinor: number;
  hwStorageSize: number;
  hwProtocol: number;
  swType: number;
  swSubType: number;
  swMajor: number;
  swMinor: number;
  swStorageSize: number;
  swProtocol: number;
  uid: Hex | null; // null when all zero (Random ID enabled)
  batchNo: Hex;
  fabKey: number;
  productionWeek: number; // decoded from BCD
  productionYear: number; // full year, e.g. 2023
  productName: string; // e.g. "NTAG 424 DNA"
  raw: Hex;
}
/** Secure-messaging mode of the tag (LRP: enabled for good). */
export type CryptoMode = 'aes' | 'lrp';
export interface TagInfo {
  anticollisionUid: Hex;
  ats: Hex | null;
  version: VersionInfo;
  randomIdLikely: boolean;
  ndefAppSelected: boolean;
  /** known from an authentication on this connection */
  cryptoMode: CryptoMode | null;
}
export interface SessionInfo {
  keyNo: number;
  ti: Hex;
  cmdCtr: number;
  mode: CryptoMode;
}
/** One TagTamper status byte: 'C' close, 'O' open, 'I' invalid (feature off). */
export type TtState = 'close' | 'open' | 'invalid' | 'unknown';
/** TTPermStatus || TTCurrStatus (GetTTStatus or SUN mirror). */
export interface TtStatus {
  perm: TtState;
  curr: TtState;
  raw: Hex;
}
export interface OriginalityResult {
  uid: Hex;
  signature: Hex | null;
  valid: boolean | null; // null = could not read (e.g. Random ID without auth)
  message: string;
}

// ---------- files ----------
/** 0..4 = key number, 14 (0xE) = free, 15 (0xF) = never */
export type AccessCond = number;
export type CommMode = 'plain' | 'mac' | 'full';

export interface AccessRights {
  read: AccessCond;
  write: AccessCond;
  readWrite: AccessCond;
  change: AccessCond;
}
export interface SdmSettings {
  uidMirror: boolean;
  readCtrMirror: boolean;
  readCtrLimitEnabled: boolean;
  encFileData: boolean;
  /** SDMOptions bit 3: TagTamper status mirroring (NTAG 424 DNA TagTamper only). */
  ttStatus?: boolean;
  asciiEncoding: boolean;
  metaRead: AccessCond; // 0..4 encrypted PICCData, E plain, F none
  fileRead: AccessCond; // 0..4 key for SDMMAC, F none
  ctrRet: AccessCond;
  uidOffset: number | null;
  readCtrOffset: number | null;
  piccDataOffset: number | null;
  /** 2-byte TTStatus mirror; inside the plaintext half of ENC data it is encrypted. */
  ttStatusOffset?: number | null;
  macInputOffset: number | null;
  encOffset: number | null;
  encLength: number | null;
  macOffset: number | null;
  readCtrLimit: number | null;
}
export interface FileSettings {
  fileNo: number;
  fileType: number;
  commMode: CommMode;
  access: AccessRights;
  size: number;
  sdmEnabled: boolean;
  sdm: SdmSettings | null;
  raw: Hex;
}
export interface FileSettingsInput {
  commMode: CommMode;
  access: AccessRights;
  sdmEnabled: boolean;
  sdm: SdmSettings | null;
}
export interface FileData {
  fileNo: number;
  offset: number;
  data: Hex;
  ascii: string;
  commModeUsed: CommMode;
}

/** `idHex` sets the record ID (IL); `shortRecord` forces SR on/off (default: automatic). */
export type NdefRecordInput = (
  | { kind: 'uri'; uri: string; /** URI identifier code 0..0x23; default: best match. */ prefix?: number | null }
  | { kind: 'text'; text: string; lang: string; utf16?: boolean }
  | { kind: 'raw'; tnf: number; typeHex: Hex; payloadHex: Hex }
) & { idHex?: Hex | null; shortRecord?: boolean | null };

export interface NdefRecord {
  tnf: number;
  typeHex: Hex;
  /** Chunks concatenated. */
  payloadHex: Hex;
  /** Present when the IL flag is set. */
  idHex: Hex | null;
  uri: string | null;
  text: string | null;
}
export interface NdefInfo {
  nlen: number;
  fileHex: Hex; // NLEN + message
  records: NdefRecord[];
}
/** Result of ndef_read. */
export interface NdefReadInfo extends NdefInfo {
  /** The session was closed first so the tag applied SDM mirroring, as for a phone. */
  sessionDropped: boolean;
}

// ---------- keys ----------
export type KeyRef =
  | { kind: 'default' } // 16 × 00
  | { kind: 'hex'; hex: Hex }
  /** A vault key: the record `id` when given (any status), else the active key, else the newest pending one. */
  | { kind: 'vault'; uid: Hex; keyNo: number; id?: string | null };

export type NewKeySource = { kind: 'random' } | { kind: 'hex'; hex: Hex };

export interface ChangeKeyRequest {
  keyNo: number; // 0..4
  newKey: NewKeySource;
  oldKey: KeyRef | null; // required for keyNo 1..4
  newKeyVersion: number; // 0..255
  /** auth key 0 used to (re)authenticate; defaults to the current session key if null */
  masterKey: KeyRef | null;
  note: string | null;
}
export interface ChangeKeyResult {
  keyNo: number;
  newKeyVersion: number;
  savedToVault: boolean;
  verified: boolean; // re-authenticated with the new key
  uid: Hex; // real UID used for the vault entry
  /** Vault record id of the new key while it is still pending (not verified). */
  pendingKeyId: string | null;
  /** The generated key, only for a random key not saved to a vault (shown once). */
  newKeyHex?: Hex;
  message: string;
}

// ---------- SUN ----------
/**
 * URL template with tokens:
 *   {PICC}  encrypted PICCData (32 hex chars)        — needs metaReadKey 0..4
 *   {UID}   plain UID (14 hex)                       — metaRead = E
 *   {CTR}   plain read counter (6 hex)               — metaRead = E
 *   {ENC:n} encrypted file data, n hex chars (n multiple of 32)
 *   {ENC:n:TT} same, with the TagTamper status in its first 2 plaintext bytes
 *   {TT}    plain TagTamper status (2 chars: TTPermStatus, TTCurrStatus)
 *   {MAC}   SDMMAC (16 hex)
 *   {MACSTART}  zero-width marker: where the MAC input starts (default: first byte of the URL text after the
 *              abbreviated NDEF URI prefix, e.g. after "https://" or "https://www.")
 * Example: https://verify.example.com/t?h=9F3A...&p={PICC}&c={MAC}
 */
export interface SunTemplateInput {
  urlTemplate: string;
  metaReadKey: AccessCond; // used when {PICC} present
  fileReadKey: AccessCond; // used when {MAC} present
  ctrRetKey: AccessCond;
  readCtrLimit: number | null;
  access: AccessRights; // access rights to apply to file 02
  commMode: CommMode;
  /** LRP PICCData takes 48 characters; default aes */
  mode?: CryptoMode;
}
/** Names of the regions in SunTemplate.offsets (pinned by a test in sun.rs). */
export type SunOffsetName = 'URIText' | 'PICCData' | 'UID' | 'SDMReadCtr' | 'SDMENCFileData' | 'SDMMACInput' | 'SDMMAC' | 'TTStatus';

export interface SunTemplate {
  urlPreview: string; // with zero placeholders
  ndefFileHex: Hex; // full T4T file content to write
  fileLength: number;
  settings: FileSettingsInput; // ready for file_change_settings(2, …)
  offsets: { name: SunOffsetName; offset: number; length: number }[];
  warnings: string[];
}
export interface SunVerifyInput {
  url: string;
  /** SDM settings as configured on the tag (from file_get_settings or a template). */
  sdm: SdmSettings;
  metaReadKey: KeyRef | null;
  fileReadKey: KeyRef | null;
  /** last accepted counter, for replay check */
  lastCounter: number | null;
  /** default aes */
  mode?: CryptoMode;
  /** NDEF file as read from the tag: offsets come from it instead of a file rebuilt from the URL. */
  fileHex?: Hex | null;
}
export interface SunVerifyResult {
  piccDataTag: number | null;
  uid: Hex | null;
  counter: number | null;
  macInput: string;
  macExpected: Hex | null;
  macReceived: Hex | null;
  macValid: boolean | null;
  encPlainHex: Hex | null;
  ttStatus: TtStatus | null;
  counterFresh: boolean | null;
  verdict: 'valid' | 'invalid' | 'replay' | 'incomplete';
  notes: string[];
}

// ---------- console ----------
export interface RawApduResult {
  data: Hex;
  sw: number;
  sessionDropped: boolean;
}

// ---------- vault ----------
export type KeyStatus = 'active' | 'pending' | 'retired';
export interface VaultKeyMeta {
  /** Stable record id: pass it to vault_reveal_key, KeyRef or vault_set_key_status. */
  id: string;
  keyNo: number;
  version: number;
  status: KeyStatus;
  createdAt: string; // ISO 8601
  note: string | null;
}
export interface VaultEntry {
  uid: Hex;
  label: string;
  notes: string;
  createdAt: string;
  updatedAt: string;
  keys: VaultKeyMeta[]; // no key bytes here
}
export interface VaultStatus {
  path: string | null;
  exists: boolean;
  unlocked: boolean;
  entryCount: number;
  autoLockMinutes: number;
}
