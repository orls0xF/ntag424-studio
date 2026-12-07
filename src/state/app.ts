// Global application state: reader, tag, session and vault status, plus the
// `run` helper that wraps every backend call with error toasts and session sync.

import { computed, reactive } from 'vue';
import * as api from '../lib/api';
import type { AppError, FileSettings, ReaderStatus, SessionInfo, TagInfo, VaultEntry, VaultStatus } from '../lib/types';
import { isCardGone, toAppError } from '../lib/errors';
import { toast, toastError } from './toasts';
import { pushApdu } from './apduLog';
import { loadPref, savePref } from './storage';

/** Identifiers of the guided tasks opened from Home (see src/views/tasks/tasks.ts). */
export type TaskId = 'read' | 'write-link' | 'secure-link' | 'protect-keys' | 'lock-forever' | 'check-link';

/** Identifiers of the advanced (expert) views, grouped under "Advanced" in the sidebar. */
export type AdvancedViewId = 'overview' | 'files' | 'sun' | 'keys' | 'config' | 'console';

/** Identifiers of every view: Home, the vault ("Your keys"), the advanced views and the task views. */
export type ViewId = 'home' | 'vault' | AdvancedViewId | `task-${TaskId}`;

/** Reactive application state. */
export const app = reactive({
  /** The app always opens on Home. */
  view: 'home' as ViewId,
  /** Bumped every time a task is opened, so each opening starts a fresh instance. */
  taskRun: 0,
  /** "Advanced" sidebar group expanded (remembered). */
  advancedOpen: loadPref('advancedOpen') === '1',
  /** Command (APDU) log turned on from the Advanced group (remembered). Shown only while Advanced is open. */
  logVisible: loadPref('logVisible') === '1',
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
  /** The command log panel is expanded (as opposed to collapsed to its title bar). */
  logOpen: loadPref('logOpen') !== '0',
  authOpen: false,
  authKeyNo: 0,
  /** URL handed to the SUN verifier from another view. */
  verifyUrl: '',
  /**
   * Bumped whenever the tag state is cleared (tag removed, replaced, reader
   * changed). Views kept alive by <KeepAlive> watch it to drop results that
   * belong to the previous tag.
   */
  cardGeneration: 0,
  booted: false,
});

/** Navigates to a view. */
export function goTo(view: ViewId): void {
  app.view = view;
}

/** Opens a guided task with a fresh state (see also `goHome` in src/views/tasks/tasks.ts). */
export function openTask(id: TaskId): void {
  app.taskRun += 1;
  app.view = `task-${id}`;
}

/** True when the current view is a guided task. */
export const inTask = computed(() => app.view.startsWith('task-'));

/** Expands or collapses the "Advanced" sidebar group. */
export function setAdvancedOpen(open: boolean): void {
  app.advancedOpen = open;
  savePref('advancedOpen', open ? '1' : '0');
}

/** Turns the command (APDU) log panel on or off. Turning it on also expands it. */
export function setLogVisible(visible: boolean): void {
  app.logVisible = visible;
  savePref('logVisible', visible ? '1' : '0');
  if (visible) setLogOpen(true);
}

/** True when the command log panel is on screen: turned on and the Advanced group is open. */
export const logShown = computed(() => app.advancedOpen && app.logVisible);

/** Expands or collapses the bottom APDU log. */
export function setLogOpen(open: boolean): void {
  app.logOpen = open;
  savePref('logOpen', open ? '1' : '0');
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
  const s = await run(() => api.vaultStatus(), { context: 'Vault', noSessionSync: true });
  if (!s) return;
  app.vault = s;
  if (s.unlocked) {
    const list = await run(() => api.vaultList(), { context: 'Vault', noSessionSync: true });
    app.vaultEntries = list ?? [];
  } else {
    app.vaultEntries = [];
  }
}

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
    if (app.booted) toast('info', 'Tag removed', 'Place it back on the reader to keep working with it.');
  } else if (!hadCard && hasCard) {
    clearCardState();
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
  if (s) toast('ok', `Authenticated with key ${keyNo}`, `Transaction ID ${s.ti}`);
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
    if (wasUnlocked && !s.unlocked) toast('info', 'Vault locked', `Locked automatically after ${s.autoLockMinutes} minutes without activity.`);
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
