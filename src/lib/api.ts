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
const changeListeners = new Set<(change: TagChange) => void>();

/** Calls `cb` after every command that may have changed the tag (whether it succeeded or not). Returns an unsubscribe function. */
export function onTagChange(cb: (change: TagChange) => void): () => void {
  changeListeners.add(cb);
  return () => changeListeners.delete(cb);
}

/** Runs a command that may change the tag and tells the listeners when it ends (a failed write may still have changed something). */
function changing<T>(change: TagChange, p: Promise<T>): Promise<T> {
  return p.finally(() => changeListeners.forEach((cb) => cb(change)));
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
export const auth = (keyNo: number, key: KeyRef) => invoke<SessionInfo>('auth', { keyNo, key });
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
  changing(req.keyNo === 0 ? 'keys' : 'content', invoke<ChangeKeyResult>('key_change', { req, confirm }));

// configuration
export const configSetRandomId = (confirm: string) => changing('content', invoke<void>('config_set_random_id', { confirm }));
export const configEnableLrp = (confirm: string) => changing('keys', invoke<void>('config_enable_lrp', { confirm }));
export const configFailedCtr = (enabled: boolean, limit: number, decrement: number, confirm: string | null = null) =>
  changing('content', invoke<void>('config_failed_ctr', { enabled, limit, decrement, confirm }));

// SUN
export const sunBuildTemplate = (input: SunTemplateInput) => invoke<SunTemplate>('sun_build_template', { input });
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
