// Typed wrappers over Tauri commands. One function per command in
// docs/ARCHITECTURE.md. Arguments are camelCase (Tauri maps them to snake_case).
import { invoke, listen, type UnlistenFn } from './bridge';
import type {
  AccessCond, ApduLogEntry, ChangeKeyRequest, ChangeKeyResult, CommMode, CryptoMode, FileData,
  FileSettings, FileSettingsInput, Hex, KeyRef, KeyStatus, NdefInfo, NdefReadInfo, NdefRecordInput,
  OriginalityResult, RawApduResult, ReaderInfo, ReaderStatus, SessionInfo, SunTemplate,
  SunTemplateInput, SunVerifyInput, SunVerifyResult, TagInfo, TtStatus, VaultEntry, VaultStatus,
} from './types';

/**
 * An irreversible or risky effect a command may only have when the call lists
 * it in `allow` (Rust `Ack`, architecture rule 3). Rust refuses the command
 * before any APDU without it; how a person confirms it is the UI's job.
 */
export type Ack = 'lock_forever' | 'free_change' | 'key_lockout' | 'random_id' | 'lrp' | 'no_backup' | 'raw_risk' | 'chained_write_off' | 'tag_tamper';

/** Phrases a person types in the UI to confirm an effect (UI only: Rust checks the Ack). */
export const CONFIRM = {
  lockForever: 'LOCK FOREVER',
  freeChange: 'FREE CHANGE',
  keyLockout: 'KEY LOCKOUT RISK',
  randomId: 'RANDOM UID FOREVER',
  lrp: 'LRP FOREVER',
  noBackup: 'NO BACKUP',
  console: 'RAW RISK',
  chainedWriteOff: 'NO CHAINED WRITE',
  tagTamper: 'TAMPER FOREVER',
} as const;

const PHRASE_ACK: Record<string, Ack> = {
  [CONFIRM.lockForever]: 'lock_forever',
  [CONFIRM.freeChange]: 'free_change',
  [CONFIRM.keyLockout]: 'key_lockout',
  [CONFIRM.randomId]: 'random_id',
  [CONFIRM.lrp]: 'lrp',
  [CONFIRM.noBackup]: 'no_backup',
  [CONFIRM.console]: 'raw_risk',
  [CONFIRM.chainedWriteOff]: 'chained_write_off',
  [CONFIRM.tagTamper]: 'tag_tamper',
};

/** The effect a typed phrase confirms: none unless it is exactly one of the phrases. */
export function ackFor(typed: string | null | undefined): Ack[] {
  const a = typed ? PHRASE_ACK[typed] : undefined;
  return a ? [a] : [];
}

/**
 * What a command may have changed on the tag: 'content' (link, files, settings,
 * configuration) or 'keys' (the master key, or anything when unsure).
 */
export type TagChange = 'content' | 'keys';
/** Extra facts about a change: `keyNo` names the one key slot a key change touched. */
export interface TagChangeDetail {
  keyNo?: number;
}
const changeListeners = new Set<(change: TagChange, detail: TagChangeDetail) => void>();

/** Calls `cb` after every command that may have changed the tag (whether it succeeded or not). Returns an unsubscribe function. */
export function onTagChange(cb: (change: TagChange, detail: TagChangeDetail) => void): () => void {
  changeListeners.add(cb);
  return () => changeListeners.delete(cb);
}

/** Runs a command that may change the tag and tells the listeners when it ends (a failed write may still have changed something). */
function changing<T>(change: TagChange, p: Promise<T>, detail: TagChangeDetail = {}): Promise<T> {
  return p.finally(() => changeListeners.forEach((cb) => cb(change, detail)));
}

/**
 * What one authentication attempt taught about a key slot. `factory` says
 * whether the key tried was the factory key (all zeros): true / false, or null
 * when not known here (a vault key: its bytes never reach the UI).
 * No key bytes are ever part of it.
 */
export interface AuthOutcome {
  keyNo: number;
  ok: boolean;
  factory: boolean | null;
  /** Status word of a failed attempt (0x91AE = wrong key), null otherwise. */
  sw: number | null;
  /** Mode of the accepted session, null when not told. */
  mode: CryptoMode | null;
}
const authListeners = new Set<(o: AuthOutcome) => void>();

/** Calls `cb` after every authentication attempt (including the check that ends a key change). Returns an unsubscribe function. */
export function onAuthOutcome(cb: (o: AuthOutcome) => void): () => void {
  authListeners.add(cb);
  return () => authListeners.delete(cb);
}
function tellAuth(o: AuthOutcome) {
  authListeners.forEach((cb) => cb(o));
}
const ZERO_KEY = /^0{32}$/;
/** True / false when the reference is / is not the factory key, null when it cannot be told without the key bytes. */
function isFactoryRef(key: KeyRef): boolean | null {
  if (key.kind === 'default') return true;
  if (key.kind === 'hex') return ZERO_KEY.test(key.hex.replace(/\s+/g, ''));
  return null;
}

// reader
export const readerList = () => invoke<ReaderInfo[]>('reader_list');
export const readerConnect = (name: string | null) => invoke<ReaderStatus>('reader_connect', { name });
export const readerDisconnect = () => invoke<ReaderStatus>('reader_disconnect');
export const readerStatus = () => invoke<ReaderStatus>('reader_status');
export const onReaderStatus = (cb: (s: ReaderStatus) => void): Promise<UnlistenFn> =>
  listen<ReaderStatus>('reader-status', (e) => cb(e.payload));
export const onApduLog = (cb: (e: ApduLogEntry) => void): Promise<UnlistenFn> =>
  listen<ApduLogEntry>('apdu-log', (e) => cb(e.payload));

// tag
/** Crypto mode of the tag on the reader, as last told by tag_info or an accepted key; SUN calls default to it. */
let tagMode: CryptoMode | null = null;
export const tagInfo = () =>
  invoke<TagInfo>('tag_info').then((t) => {
    tagMode = t.cryptoMode;
    return t;
  });
/** Advanced authentication options: NonFirst inside the session, PCDCap2 bytes (hex) instead of the default. */
export interface AuthOptions {
  nonFirst?: boolean;
  pcdCap2?: Hex | null;
}
/** `mode` null: the mode known for the tag, else AES with an LRP retry. */
export const auth = (keyNo: number, key: KeyRef, mode: CryptoMode | null = null, opts: AuthOptions = {}) =>
  invoke<SessionInfo>('auth', { keyNo, key, mode, nonFirst: opts.nonFirst ?? null, pcdCap2: opts.pcdCap2 ?? null }).then(
    (s) => {
      tagMode = s.mode;
      tellAuth({ keyNo, ok: true, factory: isFactoryRef(key), sw: null, mode: s.mode });
      return s;
    },
    (e: unknown) => {
      const sw = typeof e === 'object' && e !== null && typeof (e as { sw?: unknown }).sw === 'number' ? (e as { sw: number }).sw : null;
      tellAuth({ keyNo, ok: false, factory: isFactoryRef(key), sw, mode: null });
      throw e;
    },
  );
export const authLogout = () => invoke<void>('auth_logout');
export const sessionInfo = () => invoke<SessionInfo | null>('session_info');
export const tagGetCardUid = () => invoke<Hex>('tag_get_card_uid');
export const originalityCheck = () => invoke<OriginalityResult>('originality_check');
/** GetTTStatus (TagTamper only): measures the loop; plain, or Full inside a session. */
export const ttGetStatus = () => invoke<TtStatus>('tt_get_status');

// files
export const fileGetSettings = (fileNo: number) => invoke<FileSettings>('file_get_settings', { fileNo });
export const fileRead = (fileNo: number, offset: number, length: number, commMode: CommMode | null = null) =>
  invoke<FileData>('file_read', { fileNo, offset, length, commMode });
export const fileWrite = (fileNo: number, offset: number, dataHex: Hex, commMode: CommMode | null = null) =>
  changing('content', invoke<void>('file_write', { fileNo, offset, dataHex, commMode }));
export const fileChangeSettings = (fileNo: number, input: FileSettingsInput, allow: Ack[] = []) =>
  changing('content', invoke<FileSettings>('file_change_settings', { fileNo, input, allow }));
/** ChangeFileSettings with raw data (FileOption || AccessRights || [SDM…]); `mode` null = automatic. */
export const fileChangeSettingsRaw = (fileNo: number, dataHex: Hex, mode: CommMode | null = null, allow: Ack[] = []) =>
  changing('content', invoke<FileSettings>('file_change_settings_raw', { fileNo, dataHex, mode, allow }));
export const fileGetCounters = (fileNo: number) => invoke<number>('file_get_counters', { fileNo });
/** `keepSession`: read inside the session (the tag then returns the static SDM template). */
export const ndefRead = (keepSession = false) => invoke<NdefReadInfo>('ndef_read', { keepSession });
export const ndefWrite = (records: NdefRecordInput[]) => changing('content', invoke<NdefInfo>('ndef_write', { records }));

// keys
export const keyGetVersion = (keyNo: number) => invoke<number>('key_get_version', { keyNo });
export const keyGenerate = () => invoke<Hex>('key_generate');
/** `verify` false: skip proving the new key by unlocking with it (settings `verifyKeyChange`). */
export const keyChange = (req: ChangeKeyRequest, allow: Ack[] = [], verify = true) =>
  changing(req.keyNo === 0 ? 'keys' : 'content', invoke<ChangeKeyResult>('key_change', { req, allow, verify }), { keyNo: req.keyNo }).then((r) => {
    // The change ends by authenticating with the new key: when it worked, the slot holds that key.
    if (r.verified) tellAuth({ keyNo: r.keyNo, ok: true, factory: req.newKey.kind === 'hex' ? ZERO_KEY.test(req.newKey.hex.replace(/\s+/g, '')) : false, sw: null, mode: null });
    return r;
  });

// configuration
export const configSetRandomId = (allow: Ack[]) => changing('content', invoke<void>('config_set_random_id', { allow }));
export const configEnableLrp = (allow: Ack[]) =>
  changing('keys', invoke<void>('config_enable_lrp', { allow }).then(() => void (tagMode = 'lrp')));
export const configFailedCtr = (enabled: boolean, limit: number, decrement: number, allow: Ack[] = []) =>
  changing('content', invoke<void>('config_failed_ctr', { enabled, limit, decrement, allow }));

/** SetConfiguration 07h (key 0): `enable` is permanent (needs 'tag_tamper'); statusKey 0-4, 0xE or 0xF. */
export const configTagTamper = (enable: boolean, statusKey: AccessCond, allow: Ack[] = []) =>
  changing('content', invoke<void>('config_tag_tamper', { enable, statusKey, allow }));
/** Generic SetConfiguration: option byte and data hex (Random ID / LRP / risky counter bits need their Ack). */
export const configSet = (option: number, dataHex: Hex, allow: Ack[] = []) =>
  changing(option === 0x05 ? 'keys' : 'content', invoke<void>('config_set', { option, dataHex, allow }));

// SUN
export const sunBuildTemplate = (input: SunTemplateInput) =>
  invoke<SunTemplate>('sun_build_template', { input: { mode: tagMode ?? 'aes', ...input } });
/** ChangeFileSettings command data (hex) computed by the Rust encoder that sends it. */
export const fileSettingsEncode = (input: FileSettingsInput) => invoke<string>('file_settings_encode', { input });
export const sunVerify = (input: SunVerifyInput) =>
  invoke<SunVerifyResult>('sun_verify', { input: { mode: tagMode ?? 'aes', ...input } });

// console
export const apduRaw = (hex: Hex, allow: Ack[] = []) => changing('keys', invoke<RawApduResult>('apdu_raw', { hex, allow }));
/** One native command with the session's secure messaging (AES or LRP). */
export const nativeInSession = (cmd: number, headerHex: Hex, dataHex: Hex, mode: CommMode, allow: Ack[] = []) =>
  changing('keys', invoke<RawApduResult>('native_in_session', { cmd, headerHex, dataHex, mode, allow }));

// vault
export const vaultStatus = () => invoke<VaultStatus>('vault_status');
export const vaultCreate = (path: string, password: string) => invoke<VaultStatus>('vault_create', { path, password });
export const vaultOpen = (path: string, password: string) => invoke<VaultStatus>('vault_open', { path, password });
export const vaultLock = () => invoke<VaultStatus>('vault_lock');
export const vaultList = () => invoke<VaultEntry[]>('vault_list');
/** Reveals a vault key: record `id` when given, else the active key, else the newest pending one. */
export const vaultRevealKey = (uid: Hex, keyNo: number, id: string | null = null) => invoke<Hex>('vault_reveal_key', { uid, keyNo, id });
export const vaultSetKeyStatus = (uid: Hex, keyNo: number, id: string, status: KeyStatus) =>
  invoke<VaultEntry>('vault_set_key_status', { uid, keyNo, id, status });
export const onVaultStatus = (cb: (s: VaultStatus) => void): Promise<UnlistenFn> =>
  listen<VaultStatus>('vault-status', (e) => cb(e.payload));
export const vaultPutKey = (uid: Hex, keyNo: number, keyHex: Hex, version: number, status: KeyStatus, note: string | null) =>
  invoke<VaultEntry>('vault_put_key', { uid, keyNo, keyHex, version, status, note });
export const vaultSetLabel = (uid: Hex, label: string, notes: string) =>
  invoke<VaultEntry>('vault_set_label', { uid, label, notes });
export const vaultChangePassword = (oldPassword: string, newPassword: string) =>
  invoke<VaultStatus>('vault_change_password', { oldPassword, newPassword });
export const vaultBackup = (destPath: string) => invoke<void>('vault_backup', { destPath });
/** Idle auto-lock of Your keys, minutes; 0 = never. */
export const vaultSetAutoLock = (minutes: number) => invoke<VaultStatus>('vault_set_auto_lock', { minutes });

export type { AccessCond };
