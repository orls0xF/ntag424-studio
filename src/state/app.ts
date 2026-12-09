// Global application state: reader, tag, session and vault status, plus the
// `run` helper that wraps every backend call with error toasts and session sync.

import { computed, reactive, watch } from 'vue';
import * as api from '../lib/api';
import type { AppError, FileSettings, ReaderStatus, SessionInfo, TagInfo, VaultEntry, VaultStatus } from '../lib/types';
import { isCardGone, toAppError } from '../lib/errors';
import { toast, toastError } from './toasts';
import { pushApdu } from './apduLog';
import { settings } from './settings';

/** Identifiers of the guided tasks (see src/views/tasks/tasks.ts). */
export type TaskId = 'read' | 'write-link' | 'secure-link' | 'protect-keys' | 'lock-forever' | 'check-link';

/**
 * Everything that opens as a dialog over the chip: the guided tasks plus the
 * expert tools (see src/chip/modals.ts for the component of each id).
 */
export type ModalId = TaskId | 'file-expert' | 'sun-builder';

/** Side drawers: the vault ("Your keys"), the command log, the raw command console and Settings. */
export type DrawerId = 'vault' | 'log' | 'console' | 'settings';

/** The dialog open over the chip. */
export interface OpenModal {
  id: ModalId;
  /** Props passed to the dialog's component (see src/chip/modals.ts). */
  props: Record<string, unknown>;
  /** The dialog is talking to the tag: it cannot be closed until it ends. */
  busy: boolean;
}

/** Reactive application state. */
export const app = reactive({
  /** Dialog open over the chip (a guided task or an expert tool), or null. */
  modal: null as OpenModal | null,
  /** Bumped every time a dialog is opened, so each opening starts a fresh instance. */
  taskRun: 0,
  /** Side drawer open, or null. */
  drawer: null as DrawerId | null,
  reader: null as ReaderStatus | null,
  tag: null as TagInfo | null,
  /** Real UID obtained with GetCardUID (needed when Random ID is on). */
  realUid: null as string | null,
  session: null as SessionInfo | null,
  vault: null as VaultStatus | null,
  vaultEntries: [] as VaultEntry[],
  /** Cache of file settings read in this card session, by file number. */
  fileSettings: {} as Record<number, FileSettings>,
  tagLoading: false,
  authOpen: false,
  authKeyNo: 0,
  /** URL handed to the SUN verifier from another view. */
  verifyUrl: '',
  /**
   * Bumped whenever the tag state is cleared (tag removed, replaced, reader
   * changed). Components watch it to drop results that belong to the previous tag.
   */
  cardGeneration: 0,
  booted: false,
  /** Browser demo only: the simulated tag is being swapped for another preset (no "Tag removed" toast, no "Place a tag" card). */
  swapping: false,
});

/**
 * Opens a guided task or an expert tool as a dialog over the chip, with a
 * fresh state. `props` go to its component (see src/chip/modals.ts).
 * Close it with `goHome()` from src/views/tasks/tasks.ts (it re-reads the tag).
 */
export function openTask(id: ModalId, props: Record<string, unknown> = {}): void {
  app.taskRun += 1;
  app.modal = { id, props, busy: false };
}

/** Closes the dialog over the chip (no re-read; see `goHome` in src/views/tasks/tasks.ts). */
export function closeModal(): void {
  app.modal = null;
}

/** True while a dialog (guided task or expert tool) is open. */
export const inTask = computed(() => app.modal !== null);

/** Opens a side drawer. */
export function openDrawer(id: DrawerId): void {
  app.drawer = id;
}

/** Closes the side drawer. */
export function closeDrawer(): void {
  app.drawer = null;
}

/** Opens the drawer, or closes it when it is the one already open. */
export function toggleDrawer(id: DrawerId): void {
  app.drawer = app.drawer === id ? null : id;
}

/** Opens "Your keys" (the vault drawer). It shows above any open dialog. */
export function openVault(): void {
  openDrawer('vault');
}

/** Opens the authentication dialog, preselecting a key number. */
export function openAuth(keyNo = 0): void {
  app.authKeyNo = keyNo;
  app.authOpen = true;
}

/** True when a reader is connected and a card is in the field. */
export const cardReady = computed(() => !!app.reader?.connected && !!app.reader.cardPresent);

/** Best known real UID of the current tag (null when hidden by Random ID). */
export const tagUid = computed<string | null>(() => {
  if (app.realUid) return app.realUid;
  if (!app.tag) return null;
  if (app.tag.version.uid) return app.tag.version.uid;
  return app.tag.randomIdLikely ? null : app.tag.anticollisionUid;
});

/** Vault entry for the current tag, if any. */
export const tagVaultEntry = computed<VaultEntry | null>(() => {
  const uid = tagUid.value;
  return uid ? (app.vaultEntries.find((e) => e.uid === uid) ?? null) : null;
});

/** Options for {@link run}. */
export interface RunOptions {
  /** Toast shown on success. */
  success?: string;
  /** Prefix for the error toast title. */
  context?: string;
  /** Do not show an error toast (the caller handles it). */
  silent?: boolean;
  /** Skip the session refresh after the call. */
  noSessionSync?: boolean;
}

/**
 * Runs a backend call: shows an error toast on failure, resyncs the session
 * (any error inside secure messaging drops it) and returns `undefined` on error.
 */
export async function run<T>(fn: () => Promise<T>, opts: RunOptions = {}): Promise<T | undefined> {
  try {
    const result = await fn();
    if (opts.success) toast('ok', opts.success);
    return result;
  } catch (e) {
    const err = toAppError(e);
    if (!opts.silent) toastError(err, opts.context);
    afterError(err);
    return undefined;
  } finally {
    if (!opts.noSessionSync) void syncSession();
  }
}

/** Same as {@link run} but rethrows the {@link AppError} instead of toasting. */
export async function call<T>(fn: () => Promise<T>): Promise<T> {
  try {
    return await fn();
  } catch (e) {
    const err = toAppError(e);
    afterError(err);
    throw err;
  } finally {
    void syncSession();
  }
}

/** Resyncs global state after a failed call: the tag may be gone, or the vault may have auto-locked. */
function afterError(err: AppError): void {
  if (isCardGone(err)) void refreshReader();
  if (err.code === 'vault') void refreshVault();
}

/** Refreshes the session info (no APDU is sent). */
export async function syncSession(): Promise<void> {
  try {
    app.session = await api.sessionInfo();
  } catch {
    app.session = null;
  }
}

/** Refreshes the reader status. */
export async function refreshReader(): Promise<void> {
  const s = await run(() => api.readerStatus(), { context: 'Reader', noSessionSync: true });
  if (s) applyReaderStatus(s);
}

/** Refreshes the vault status and, when unlocked, its entries. */
export async function refreshVault(): Promise<void> {
  const s = await run(() => api.vaultStatus(), { context: 'Your keys', noSessionSync: true });
  if (!s) return;
  app.vault = s;
  void syncAutoLock();
  if (s.unlocked) {
    const list = await run(() => api.vaultList(), { context: 'Your keys', noSessionSync: true });
    app.vaultEntries = list ?? [];
  } else {
    app.vaultEntries = [];
  }
}

/** Sends the auto-lock setting to the backend when it differs (older backends: ignored). */
async function syncAutoLock(): Promise<void> {
  if (!app.vault || app.vault.autoLockMinutes === settings.autoLockMinutes) return;
  try {
    app.vault = await api.vaultSetAutoLock(settings.autoLockMinutes);
  } catch {
    /* not supported */
  }
}
watch(() => settings.autoLockMinutes, () => void syncAutoLock());

function clearCardState() {
  app.tag = null;
  app.realUid = null;
  app.session = null;
  app.fileSettings = {};
  app.cardGeneration += 1;
}

function applyReaderStatus(s: ReaderStatus) {
  const hadCard = !!app.reader?.cardPresent && !!app.reader.connected;
  app.reader = s;
  const hasCard = !!s.connected && s.cardPresent;
  if (hadCard && !hasCard) {
    clearCardState();
    if (app.booted && !app.swapping) toast('info', 'Tag removed');
  } else if (!hadCard && hasCard) {
    clearCardState();
    app.swapping = false;
    void loadTag();
  }
}

/** Reads tag info (UID, version) and selects the NDEF application. Drops the session. */
export async function loadTag(): Promise<void> {
  if (app.tagLoading) return;
  app.tagLoading = true;
  try {
    const t = await run(() => api.tagInfo(), { context: 'Tag' });
    if (t) {
      app.tag = t;
      app.fileSettings = {};
    }
  } finally {
    app.tagLoading = false;
  }
}

/** Connects to a reader (null = first PICC reader). */
export async function connectReader(name: string | null): Promise<void> {
  const s = await run(() => api.readerConnect(name), { context: 'Reader' });
  if (s) applyReaderStatus(s);
}

/** Disconnects from the current reader. */
export async function disconnectReader(): Promise<void> {
  const s = await run(() => api.readerDisconnect(), { context: 'Reader' });
  if (s) {
    clearCardState();
    applyReaderStatus(s);
  }
}

/** Authenticates (EV2First) and stores the session. */
export async function authenticate(keyNo: number, key: Parameters<typeof api.auth>[1]): Promise<SessionInfo | undefined> {
  const s = await run(() => api.auth(keyNo, key), { context: `Authenticate key ${keyNo}` });
  if (s) toast('ok', `Key ${keyNo} unlocked`);
  return s;
}

/** Ends the current session. */
export async function logout(): Promise<void> {
  await run(() => api.authLogout(), { context: 'Logout' });
}

/** Reads and caches file settings. */
export async function loadFileSettings(fileNo: number, silent = false): Promise<FileSettings | undefined> {
  const fs = await run(() => api.fileGetSettings(fileNo), { context: `File ${fileNo}`, silent });
  if (fs) app.fileSettings = { ...app.fileSettings, [fileNo]: fs };
  return fs;
}

/** Boots the app: subscribes to events, loads reader and vault status, auto-connects. */
export async function boot(): Promise<void> {
  await api.onApduLog((e) => pushApdu(e));
  await api.onReaderStatus((s) => applyReaderStatus(s));
  await api.onVaultStatus((s) => {
    const wasUnlocked = !!app.vault?.unlocked;
    void refreshVault();
    if (wasUnlocked && !s.unlocked) toast('info', 'Your keys locked', `Auto-lock after ${s.autoLockMinutes} min idle`);
  });
  await refreshVault();
  const s = await run(() => api.readerStatus(), { context: 'Reader', noSessionSync: true });
  if (s) {
    applyReaderStatus(s);
    if (!s.connected && s.readers.length > 0) await connectReader(null);
  }
  await syncSession();
  app.booted = true;
}
