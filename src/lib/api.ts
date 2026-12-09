// Typed wrappers over Tauri commands. One function per command in
// docs/ARCHITECTURE.md. Arguments are camelCase (Tauri maps them to snake_case).
import { invoke, listen, type UnlistenFn } from './bridge';
import type {
  AccessCond, ApduLogEntry, ChangeKeyRequest, ChangeKeyResult, CommMode, FileData,
  FileSettings, FileSettingsInput, Hex, KeyRef, KeyStatus, NdefInfo, NdefReadInfo, NdefRecordInput,
  OriginalityResult, RawApduResult, ReaderInfo, ReaderStatus, SessionInfo, SunTemplate,
  SunTemplateInput, SunVerifyInput, SunVerifyResult, TagInfo, VaultEntry, VaultStatus,
} from './types';

export const CONFIRM = {
  lockForever: 'LOCK FOREVER',
  freeChange: 'FREE CHANGE',
  keyLockout: 'KEY LOCKOUT RISK',
  randomId: 'RANDOM UID FOREVER',
  lrp: 'LRP FOREVER',
  noBackup: 'NO BACKUP',
  console: 'RAW RISK',
} as const;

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
export const tagInfo = () => invoke<TagInfo>('tag_info');
export const auth = (keyNo: number, key: KeyRef) =>
  invoke<SessionInfo>('auth', { keyNo, key }).then(
    (s) => {
      tellAuth({ keyNo, ok: true, factory: isFactoryRef(key), sw: null });
      return s;
    },
    (e: unknown) => {
      const sw = typeof e === 'object' && e !== null && typeof (e as { sw?: unknown }).sw === 'number' ? (e as { sw: number }).sw : null;
      tellAuth({ keyNo, ok: false, factory: isFactoryRef(key), sw });
      throw e;
    },
  );
export const authLogout = () => invoke<void>('auth_logout');
export const sessionInfo = () => invoke<SessionInfo | null>('session_info');
export const tagGetCardUid = () => invoke<Hex>('tag_get_card_uid');
export const originalityCheck = () => invoke<OriginalityResult>('originality_check');

// files
export const fileGetSettings = (fileNo: number) => invoke<FileSettings>('file_get_settings', { fileNo });
export const fileRead = (fileNo: number, offset: number, length: number, commMode: CommMode | null = null) =>
  invoke<FileData>('file_read', { fileNo, offset, length, commMode });
export const fileWrite = (fileNo: number, offset: number, dataHex: Hex, commMode: CommMode | null = null) =>
  changing('content', invoke<void>('file_write', { fileNo, offset, dataHex, commMode }));
export const fileChangeSettings = (fileNo: number, input: FileSettingsInput, confirm: string | null = null) =>
  changing('content', invoke<FileSettings>('file_change_settings', { fileNo, input, confirm }));
export const fileGetCounters = (fileNo: number) => invoke<number>('file_get_counters', { fileNo });
export const ndefRead = () => invoke<NdefReadInfo>('ndef_read');
export const ndefWrite = (records: NdefRecordInput[]) => changing('content', invoke<NdefInfo>('ndef_write', { records }));

// keys
export const keyGetVersion = (keyNo: number) => invoke<number>('key_get_version', { keyNo });
export const keyGenerate = () => invoke<Hex>('key_generate');
export const keyChange = (req: ChangeKeyRequest, confirm: string | null = null) =>
  changing(req.keyNo === 0 ? 'keys' : 'content', invoke<ChangeKeyResult>('key_change', { req, confirm }), { keyNo: req.keyNo }).then((r) => {
    // The change ends by authenticating with the new key: when it worked, the slot holds that key.
    if (r.verified) tellAuth({ keyNo: r.keyNo, ok: true, factory: req.newKey.kind === 'hex' ? ZERO_KEY.test(req.newKey.hex.replace(/\s+/g, '')) : false, sw: null });
    return r;
  });

// configuration
export const configSetRandomId = (confirm: string) => changing('content', invoke<void>('config_set_random_id', { confirm }));
export const configEnableLrp = (confirm: string) => changing('keys', invoke<void>('config_enable_lrp', { confirm }));
export const configFailedCtr = (enabled: boolean, limit: number, decrement: number, confirm: string | null = null) =>
  changing('content', invoke<void>('config_failed_ctr', { enabled, limit, decrement, confirm }));

// SUN
export const sunBuildTemplate = (input: SunTemplateInput) => invoke<SunTemplate>('sun_build_template', { input });
/** ChangeFileSettings command data (hex) computed by the Rust encoder that sends it. */
export const fileSettingsEncode = (input: FileSettingsInput) => invoke<string>('file_settings_encode', { input });
export const sunVerify = (input: SunVerifyInput) => invoke<SunVerifyResult>('sun_verify', { input });

// console
export const apduRaw = (hex: Hex, confirm: string | null = null) => changing('keys', invoke<RawApduResult>('apdu_raw', { hex, confirm }));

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

export type { AccessCond };
