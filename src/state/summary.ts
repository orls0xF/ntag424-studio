// What the app knows about the tag on the reader, for the chip screen and the
// guided tasks.
//
// useTagSummary() returns one shared, reactive summary. It reads the tag only
// with read-only commands, automatically when a tag appears, and resets
// everything when the tag is removed or replaced:
//   tagInfo, GetFileSettings of files 1, 2 and 3, the link (file 2) like a
//   phone does, files 1 and 3 when they can be read without a key (or with the
//   key currently unlocked), the tap counter when it can be read, and on an
//   NTAG 424 DNA TagTamper the tamper loop (GetTTStatus, only with no key unlocked).
// It never authenticates by itself. The keys check (one authentication attempt
// with the factory key) and the genuine-chip check run only when asked.
//
// Any command that may change the tag (see api.onTagChange) marks the summary
// stale, wherever it was sent from. A stale summary is read again as soon as
// nothing else is talking to the tag: right away on the chip screen (unless a
// caller holds the tag with holdTag()), when a dialog is opened, and when it is
// closed. Re-reading keeps an open session (the unlocked key): tagInfo, which
// would end it, is only sent when no key is unlocked.
//
// What is learned about each key slot (factory key, your own key, not known)
// comes from every authentication attempt, wherever it was made (api.onAuthOutcome).
//
//   const { summary, refresh, refreshFull, checkKeys, checkKey, checkGenuine, noteKeys, readContents, readCounterNow, holdTag } = useTagSummary();
//   summary.present / summary.keys / summary.keyStates[2] / summary.files[3].data …   (readonly, reactive, no .value)

import { computed, effectScope, reactive, readonly, watch } from 'vue';
import * as api from '../lib/api';
import type { AccessCond, CryptoMode, FileSettings, Hex, NdefReadInfo, TtStatus } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { linkIsDynamic } from '../lib/secureLink';
import { hexToBytes } from '../lib/hex';
import { ndefInfoFromFile } from '../lib/ndef';
import { toAppError } from '../lib/errors';
import { plainError } from '../lib/plainErrors';
import { app, call, cardReady, loadTag, syncSession, tagUid } from './app';
import { settings } from './settings';
import { FACTORY_KEY_HEX, rememberKey, reopenRef } from './knownKeys';

/** What is known about one key slot. Only learned from authentication attempts (or a task's `noteKeys`). */
export type KeysState = 'unknown' | 'factory' | 'custom' | 'checking';
/** Who can rewrite the tag's content: anyone, someone with a key, nobody ever, or not known. */
export type WriteProtection = 'open' | 'key' | 'locked' | 'unknown';
/** Result of the genuine NXP chip check. Only known after `checkGenuine()`. */
export type GenuineState = 'unknown' | 'yes' | 'no';
/** The three files of the NTAG 424 DNA. */
export type FileNo = 1 | 2 | 3;
export const FILE_NUMBERS: readonly FileNo[] = [1, 2, 3];

/** What a phone sees in file 2. */
export interface LinkSummary {
  /** 'unknown' = not read (yet) or unreadable, 'empty' = nothing on the tag, 'link' = a web link, 'other' = something else (text, …). */
  status: 'unknown' | 'empty' | 'link' | 'other';
  /** The link as a phone reads it now (for a secure link, the latest one-time version). */
  url: string | null;
  /** True when the link changes at every tap (secure link). */
  dynamic: boolean;
  /** Text content when the tag holds text instead of a link. */
  text: string | null;
}

/** What was read from one file. */
export interface FileSnapshot {
  fileNo: FileNo;
  /** Its settings (GetFileSettings needs no key), null when not read (yet) or unreadable. */
  settings: FileSettings | null;
  /** Plain message when the settings could not be read. */
  settingsNote: string | null;
  /** Content as read (uppercase hex), null when not read: no tag, protected by a key that is not unlocked, or an error. */
  data: Hex | null;
  /** How the content was read: 'free' (no key needed) or the number of the key that was unlocked. */
  readWith: 'free' | number | null;
  /**
   * True when `data` is the link file read inside a session: the tag does not
   * fill in the per-tap codes then, so they show as placeholders (zeros).
   */
  template: boolean;
  /** Plain message when the content could not be read. */
  dataNote: string | null;
}

/** Plain-language summary of the tag on the reader. */
export interface TagSummary {
  /** A reader is connected. */
  readerConnected: boolean;
  /** A tag is on the reader. */
  present: boolean;
  /** The basic tag information has been read. */
  identified: boolean;
  /** A refresh (read-only) is running. */
  loading: boolean;
  /** Product name, e.g. "NTAG 424 DNA". */
  productName: string | null;
  /** Serial number (UID), null when the tag hides it (random UID). */
  uid: string | null;
  /** The serial number changes at every tap (random UID is on). */
  uidRandom: boolean;
  /** The master key (key 0): same as keyStates[0]. */
  keys: KeysState;
  /** What is known about each key slot, index = key number 0..4. */
  keyStates: readonly KeysState[];
  /** Plain message when the last keys check was inconclusive. */
  keysNote: string | null;
  /** Crypto mode told by an accepted key on this tag (null = not known yet). */
  cryptoMode: CryptoMode | null;
  link: LinkSummary;
  /** Plain message when the link could not be read. */
  linkNote: string | null;
  writeProtection: WriteProtection;
  genuine: GenuineState;
  /** A genuine-chip check is running. */
  checkingGenuine: boolean;
  /** Plain message about the last genuine check (why it could not be done, or details). */
  genuineNote: string | null;
  /** Raw settings of the link file (file 2), for tasks that need the details. */
  fileSettings: FileSettings | null;
  /** Raw result of the last link read, for tasks that need the details. */
  ndef: NdefReadInfo | null;
  /** Files 1, 2 and 3 (key = file number). */
  files: Readonly<Record<FileNo, FileSnapshot>>;
  /** Tap counter (SDM read counter of file 2), null when not read. */
  counter: number | null;
  /** How the tap counter was read: 'free' or the number of the unlocked key. */
  counterWith: 'free' | number | null;
  /** Plain message when the tap counter could not be read. */
  counterNote: string | null;
  /** The tag is an NTAG 424 DNA TagTamper (GetVersion HW subtype 08h). */
  tagTamper: boolean;
  /** Last GetTTStatus answer, null when not read. */
  tt: TtStatus | null;
  /** How `tt` was read: 'free' (no key unlocked) or the unlocked key number. */
  ttWith: 'free' | number | null;
  /** Status word of the last GetTTStatus refusal (919D no access, 91AE needs a key). */
  ttSw: number | null;
  /** Plain message when GetTTStatus failed (e.g. needs a key, no access). */
  ttNote: string | null;
  /** Something may have changed on the tag since the last read; it will be read again. */
  stale: boolean;
}

function emptyFile(fileNo: FileNo): FileSnapshot {
  return { fileNo, settings: null, settingsNote: null, data: null, readWith: null, template: false, dataNote: null };
}

const state = reactive({
  loading: false,
  keyStates: ['unknown', 'unknown', 'unknown', 'unknown', 'unknown'] as KeysState[],
  keysNote: null as string | null,
  cryptoMode: null as CryptoMode | null,
  genuine: 'unknown' as GenuineState,
  checkingGenuine: false,
  genuineNote: null as string | null,
  ndef: null as NdefReadInfo | null,
  linkNote: null as string | null,
  files: { 1: emptyFile(1), 2: emptyFile(2), 3: emptyFile(3) } as Record<FileNo, FileSnapshot>,
  counter: null as number | null,
  /** How the counter was read: 'free' or the unlocked key number. */
  counterWith: null as 'free' | number | null,
  counterNote: null as string | null,
  tt: null as TtStatus | null,
  ttWith: null as 'free' | number | null,
  ttSw: null as number | null,
  ttNote: null as string | null,
  /** Something may have changed on the tag since the last read. */
  stale: false,
  /** Callers holding the tag (see holdTag): no automatic re-read meanwhile. */
  holds: 0,
});

/** Incremented on reset and on each detail read, so stale results are dropped. */
let readToken = 0;
/** True while refresh() reads the tag info itself (the tag watcher must not read the details twice). */
let manualRefresh = false;
let inflight: Promise<void> | null = null;

function reset(): void {
  readToken += 1;
  state.loading = false;
  state.keyStates = ['unknown', 'unknown', 'unknown', 'unknown', 'unknown'];
  state.keysNote = null;
  state.cryptoMode = null;
  state.genuine = 'unknown';
  state.checkingGenuine = false;
  state.genuineNote = null;
  state.ndef = null;
  state.linkNote = null;
  state.files = { 1: emptyFile(1), 2: emptyFile(2), 3: emptyFile(3) };
  state.counter = null;
  state.counterWith = null;
  state.counterNote = null;
  state.tt = null;
  state.ttWith = null;
  state.ttSw = null;
  state.ttNote = null;
  state.stale = false;
}

const isTagTamper = computed(() => ((app.tag?.version.hwSubType ?? 0) & 0x0f) === 0x08);

/**
 * GetTTStatus (TagTamper only): measures the loop. Without a session it is sent
 * plain; inside one it is encrypted, and a refusal ends the session, so the
 * automatic read skips it while a key is unlocked (`manual` sends it anyway).
 */
async function readTt(current: () => boolean, manual = false): Promise<void> {
  if (!isTagTamper.value || (!manual && app.session)) return;
  try {
    const keyNo = app.session?.keyNo ?? null;
    const t = await call(() => api.ttGetStatus());
    if (!current()) return;
    state.tt = t;
    state.ttWith = keyNo ?? 'free';
    state.ttSw = null;
    state.ttNote = null;
  } catch (e) {
    if (!current()) return;
    const sw = toAppError(e).sw;
    state.ttSw = sw;
    state.ttNote = sw === 0x919d ? 'No access (set to Never)' : sw === 0x91ae ? 'Needs its key' : plainError(e);
  }
}

/** Reads the tamper loop now. Returns the status, or null when it could not be read. */
async function readTtNow(): Promise<TtStatus | null> {
  if (!cardReady.value) return null;
  const gen = app.cardGeneration;
  await readTt(() => gen === app.cardGeneration, true);
  return state.tt;
}

/** True when one of the conditions is free access or the given key. */
function grants(conds: AccessCond[], keyNo: number | null): 'free' | number | null {
  if (conds.includes(FREE)) return 'free';
  if (keyNo !== null && conds.includes(keyNo)) return keyNo;
  return null;
}

/** How the content of a file can be read now: 'free', the unlocked key number, or null (not readable now). */
function readAccess(fs: FileSettings | null, keyNo: number | null): 'free' | number | null {
  if (!fs) return null;
  return grants([fs.access.read, fs.access.readWrite], keyNo);
}

function setFile(fileNo: FileNo, patch: Partial<FileSnapshot>): void {
  state.files = { ...state.files, [fileNo]: { ...state.files[fileNo], ...patch } };
}

/**
 * Reads one file's content when it can be read now. File 2 is read like a
 * phone (ndefRead) unless a key is unlocked and the link is a secure link that
 * anyone may read: the tag would end the session to fill in the per-tap codes,
 * so it is read with file_read instead and the codes stay placeholders.
 */
async function readContent(fileNo: FileNo, current: () => boolean): Promise<void> {
  const fs = state.files[fileNo].settings;
  const keyNo = app.session?.keyNo ?? null;
  const access = readAccess(fs, keyNo);
  if (!fs || access === null) {
    if (current()) {
      setFile(fileNo, { data: null, readWith: null, template: false, dataNote: null });
      if (fileNo === 2) {
        state.ndef = null;
        state.linkNote = fs && fs.access.read === NEVER && fs.access.readWrite === NEVER ? 'Never readable' : 'Needs a key to read';
      }
    }
    return;
  }
  try {
    if (fileNo === 2) {
      if (keyNo !== null && fs.sdmEnabled && access === 'free') {
        const d = await call(() => api.fileRead(2, 0, 0));
        if (!current()) return;
        const info = ndefInfoFromFile(hexToBytes(d.data));
        state.ndef = { ...info, sessionDropped: false };
        state.linkNote = null;
        setFile(2, { data: d.data, readWith: access, template: true, dataNote: null });
      } else {
        const info = await call(() => api.ndefRead(settings.readInSession));
        if (!current()) return;
        state.ndef = info;
        state.linkNote = null;
        // Inside a session the tag does not fill in the per-tap codes.
        const template = !info.sessionDropped && keyNo !== null && fs.sdmEnabled;
        setFile(2, { data: info.fileHex, readWith: info.sessionDropped ? 'free' : access, template, dataNote: null });
      }
    } else {
      const d = await call(() => api.fileRead(fileNo, 0, 0));
      if (!current()) return;
      setFile(fileNo, { data: d.data, readWith: access, template: false, dataNote: null });
    }
  } catch (e) {
    if (!current()) return;
    const note = toAppError(e).sw === 0x919d ? 'Needs a key to read' : plainError(e);
    setFile(fileNo, { data: null, readWith: null, template: false, dataNote: note });
    if (fileNo === 2) {
      state.ndef = null;
      state.linkNote = note;
    }
  }
}

/** How the tap counter can be read now: 'free', the unlocked key number, or null (not readable now, or no secure link). */
function counterAccess(): 'free' | number | null {
  const fs = state.files[2].settings;
  const sdm = fs?.sdmEnabled ? fs.sdm : null;
  return sdm && sdm.ctrRet !== NEVER ? grants([sdm.ctrRet], app.session?.keyNo ?? null) : null;
}

/** Forgets the tap counter (its rules changed, or it cannot be read now: an old number must not stay on screen). */
function forgetCounter(): void {
  state.counter = null;
  state.counterWith = null;
}

/** Reads the tap counter when the tag lets it be read now (free, or with the unlocked key); forgets it otherwise. */
async function readCounter(current: () => boolean): Promise<void> {
  const access = counterAccess();
  if (access === null) {
    if (current()) {
      forgetCounter();
      state.counterNote = null;
    }
    return;
  }
  try {
    const c = await call(() => api.fileGetCounters(2));
    if (!current()) return;
    state.counter = c;
    state.counterWith = access;
    state.counterNote = null;
  } catch (e) {
    if (current()) state.counterNote = plainError(e);
  }
}

/** Reads the settings of the three files, their readable content and the tap counter (read-only). */
async function readDetails(): Promise<void> {
  if (!cardReady.value) return;
  const token = ++readToken;
  const gen = app.cardGeneration;
  const current = () => token === readToken && gen === app.cardGeneration;
  state.loading = true;
  try {
    for (const n of FILE_NUMBERS) {
      try {
        const fs = await call(() => api.fileGetSettings(n));
        if (!current()) return;
        // The link's settings changed (secure link set up or off, new rules, locked): the old count no longer holds.
        if (n === 2 && fs.raw !== state.files[2].settings?.raw) forgetCounter();
        setFile(n, { settings: fs, settingsNote: null });
        app.fileSettings = { ...app.fileSettings, [n]: fs };
      } catch (e) {
        if (!current()) return;
        setFile(n, { settings: null, settingsNote: plainError(e) });
      }
    }
    // The link first: like a phone, reading it moves the tap counter on, which is then read.
    for (const n of [2, 1, 3] as FileNo[]) {
      await readContent(n, current);
      if (!current()) return;
    }
    await readCounter(current);
    await readTt(current);
  } finally {
    if (token === readToken) state.loading = false;
  }
}

/** Reads the tap counter now (read-only; free or with the unlocked key). Returns it, or null when it cannot be read. */
async function readCounterNow(): Promise<number | null> {
  if (!cardReady.value) return null;
  const gen = app.cardGeneration;
  await readCounter(() => gen === app.cardGeneration);
  return state.counter;
}

/**
 * Re-reads the content that depends on the unlocked key, without reading the
 * settings again: files that need a key are read when the unlocked key opens
 * them and forgotten otherwise; the tap counter likewise. Content anyone can
 * read is kept as it is (the link is not read again, so the tap counter does
 * not move). Call it after unlocking or locking a key.
 */
async function readContents(): Promise<void> {
  if (!cardReady.value || !app.tag) return;
  const token = ++readToken;
  const gen = app.cardGeneration;
  const current = () => token === readToken && gen === app.cardGeneration;
  const keyNo = app.session?.keyNo ?? null;
  state.loading = true;
  try {
    for (const n of [2, 1, 3] as FileNo[]) {
      const f = state.files[n];
      const access = readAccess(f.settings, keyNo);
      // Anyone can read it and it was read: keep it (unless it is the link read inside a session, with placeholders, and no key is unlocked now).
      if (access === 'free' && f.readWith === 'free' && f.data !== null && !(f.template && keyNo === null)) continue;
      if (access === null) {
        // Read with another key Studio can open again with nothing asked: keep it.
        if (keptWithKnownKey(n)) continue;
        setFile(n, { data: null, readWith: null, template: false, dataNote: null });
        if (n === 2) state.ndef = null;
        continue;
      }
      if (f.readWith === access && f.data !== null) continue;
      await readContent(n, current);
      if (!current()) return;
    }
    // The tap counter: read once when it can be read now, forgotten as soon as it cannot be read now.
    const ctr = counterAccess();
    if (ctr === null) forgetCounter();
    else if (state.counter === null || state.counterWith !== ctr) await readCounter(current);
  } finally {
    if (token === readToken) state.loading = false;
  }
}

/**
 * Re-reads the tag with read-only commands: tag info (only when no key is
 * unlocked, because it ends the session), the three files' settings, their
 * readable content and the tap counter. Like a phone tap, reading a secure link
 * moves its tap counter on by one. Keeps the keys and genuine results (they
 * belong to the same physical tag). Safe as a click handler (takes no argument).
 */
function refresh(): Promise<void> {
  return refreshWith(false);
}

/** Like {@link refresh}, but always reads the tag info first (an unlocked key is locked again). */
function refreshFull(): Promise<void> {
  return refreshWith(true);
}

function refreshWith(full: boolean): Promise<void> {
  if (!cardReady.value) return Promise.resolve();
  inflight ??= (async () => {
    state.stale = false;
    if (full || !app.session || !app.tag) {
      manualRefresh = true;
      try {
        await loadTag();
      } finally {
        manualRefresh = false;
      }
    }
    if (app.tag) await readDetails();
  })().finally(() => {
    inflight = null;
  });
  return inflight;
}

/**
 * Checks whether the master key is still the factory key: one authentication
 * attempt with the factory key, then the session is closed (any unlocked key is
 * locked again). Safe as a click handler. A wrong-key answer means the tag has its own key there. On a
 * protected tag each check counts as one failed attempt. Returns the new state.
 */
async function checkKeys(): Promise<KeysState> {
  return checkKey(0);
}

/** {@link checkKeys} for any key slot (0..4). */
async function checkKey(keyNo: number): Promise<KeysState> {
  if (!cardReady.value || state.keyStates[keyNo] === 'checking') return state.keyStates[keyNo];
  const gen = app.cardGeneration;
  const before = state.keyStates[keyNo];
  state.keyStates[keyNo] = 'checking';
  state.keysNote = null;
  let result: KeysState = before;
  let note: string | null = null;
  try {
    await call(() => api.auth(keyNo, { kind: 'default' }));
    result = 'factory';
    if (gen === app.cardGeneration) rememberKey(keyNo, FACTORY_KEY_HEX, 'factory');
    try {
      await call(() => api.authLogout());
    } catch {
      /* the session is dropped anyway when the tag leaves */
    }
  } catch (e) {
    if (toAppError(e).sw === 0x91ae) result = 'custom';
    else note = plainError(e);
  }
  if (gen === app.cardGeneration) {
    state.keyStates[keyNo] = result;
    state.keysNote = note;
  }
  return result;
}

/** Checks the NXP signature of the chip (read-only). Returns the new state. */
async function checkGenuine(): Promise<GenuineState> {
  if (!cardReady.value || state.checkingGenuine) return state.genuine;
  const gen = app.cardGeneration;
  state.checkingGenuine = true;
  state.genuineNote = null;
  try {
    const r = await call(() => api.originalityCheck());
    if (gen !== app.cardGeneration) return 'unknown';
    state.genuine = r.valid === true ? 'yes' : r.valid === false ? 'no' : 'unknown';
    if (r.valid === null) {
      state.genuineNote = app.tag?.randomIdLikely
        ? 'Random ID: unlock any key first.'
        : 'No signature returned.';
    }
    return state.genuine;
  } catch (e) {
    if (gen === app.cardGeneration) {
      state.genuine = 'unknown';
      state.genuineNote = plainError(e);
    }
    return 'unknown';
  } finally {
    if (gen === app.cardGeneration) state.checkingGenuine = false;
  }
}

/**
 * Lets a task record what it learned about the keys (e.g. 'custom' after
 * changing the master key). `which` is the key number (default 0, the master
 * key) or 'all' for the five keys.
 */
function noteKeys(keys: Exclude<KeysState, 'checking'>, which: number | 'all' = 0): void {
  if (which === 'all') state.keyStates = state.keyStates.map(() => keys);
  else state.keyStates[which] = keys;
  state.keysNote = null;
}

/** SDM codes from the tag on the reader checked out with the factory value of these keys: they are factory keys. */
export function noteFactoryKeys(keys: number[]): void {
  if (!cardReady.value) return;
  for (const k of new Set(keys)) {
    if (!(k >= 0 && k <= 4)) continue;
    state.keyStates[k] = 'factory';
    rememberKey(k, FACTORY_KEY_HEX, 'factory');
  }
}

/** Learns from any authentication attempt, wherever it was made. */
function learnFromAuth(o: api.AuthOutcome): void {
  if (!(o.keyNo >= 0 && o.keyNo <= 4) || !cardReady.value) return;
  if (o.ok) {
    state.cryptoMode = o.mode ?? state.cryptoMode;
    // A key from the vault: its bytes are not known here; it is "yours" unless it was already found to be the factory key.
    const next: KeysState = o.factory === true ? 'factory' : o.factory === false ? 'custom' : state.keyStates[o.keyNo] === 'factory' ? 'factory' : 'custom';
    state.keyStates[o.keyNo] = next;
  } else if (o.sw === 0x91ae && o.factory === true) {
    state.keyStates[o.keyNo] = 'custom';
  }
}

/**
 * Holds the tag while `fn` runs several commands in a row (for example unlock,
 * write, read back): no automatic re-read starts in between. When it ends, the
 * tag is read again if anything may have changed. Returns what `fn` returns.
 */
async function holdTag<T>(fn: () => Promise<T>): Promise<T> {
  state.holds += 1;
  try {
    return await fn();
  } finally {
    state.holds -= 1;
    scheduleAutoRefresh();
  }
}

/** The file's content was read with a key Studio can open again with nothing asked (its value is known). */
function keptWithKnownKey(n: FileNo): boolean {
  const f = state.files[n];
  return typeof f.readWith === 'number' && f.data !== null && reopenRef(f.readWith) !== null;
}

/**
 * Reads the files that only another key can read, when Studio knows that key
 * (the factory key, or one already unlocked or typed): opens it for a moment,
 * reads, and opens the key that was unlocked before again. Nothing is asked.
 */
async function readWithKnownKeys(): Promise<void> {
  if (!cardReady.value || !app.tag) return;
  const gen = app.cardGeneration;
  const before = app.session?.keyNo ?? null;
  const current = () => gen === app.cardGeneration;
  await holdTag(async () => {
    let switched = false;
    try {
      for (const n of [1, 2, 3] as FileNo[]) {
        const f = state.files[n];
        if (!f.settings || f.data !== null || readAccess(f.settings, app.session?.keyNo ?? null) !== null) continue;
        const keyNo = [f.settings.access.read, f.settings.access.readWrite].find(
          (k): k is number => typeof k === 'number' && k <= 4 && reopenRef(k) !== null,
        );
        if (keyNo === undefined) continue;
        const ref = reopenRef(keyNo);
        if (!ref || !current()) return;
        await call(() => api.auth(keyNo, ref));
        switched = true;
        await syncSession();
        await readContent(n, current);
      }
    } catch {
      /* a key the tag refused or a read that failed: what was read stays */
    } finally {
      // Back to the key that was unlocked before.
      if (switched && current() && before !== null && app.session?.keyNo !== before) {
        const ref = reopenRef(before);
        try {
          if (ref) await call(() => api.auth(before, ref));
        } catch {
          /* it stays locked: the chip shows it */
        }
        await syncSession();
      }
    }
  });
}

/** True when the chip screen is in front and nobody else is talking to the tag. */
function idle(): boolean {
  return !app.modal && app.drawer !== 'console' && state.holds === 0 && !app.authOpen;
}

let autoTimer: ReturnType<typeof setTimeout> | null = null;
function scheduleAutoRefresh(): void {
  if (autoTimer) clearTimeout(autoTimer);
  autoTimer = setTimeout(() => {
    autoTimer = null;
    if (state.stale && idle()) void refresh();
  }, 250);
}

function writeProtectionOf(fs: FileSettings | null): WriteProtection {
  if (!fs) return 'unknown';
  const { write, readWrite, change } = fs.access;
  if (write === FREE || readWrite === FREE || change === FREE) return 'open';
  if (write === NEVER && readWrite === NEVER && change === NEVER) return 'locked';
  return 'key';
}

const link = computed<LinkSummary>(() => {
  const ndef = state.ndef;
  const fs = state.files[2].settings;
  // A plain link written over a secure one keeps the settings but no longer changes (see lib/secureLink.ts).
  const dynamic = linkIsDynamic(fs, ndef?.nlen ?? null);
  if (!ndef) return { status: 'unknown', url: null, dynamic, text: null };
  const uri = ndef.records.find((r) => r.uri)?.uri ?? null;
  if (uri) return { status: 'link', url: uri, dynamic, text: null };
  if (!ndef.records.length) return { status: 'empty', url: null, dynamic: false, text: null };
  return { status: 'other', url: null, dynamic, text: ndef.records.find((r) => r.text !== null)?.text ?? null };
});

const summary: Readonly<TagSummary> = readonly(
  reactive({
    readerConnected: computed(() => !!app.reader?.connected),
    present: cardReady,
    identified: computed(() => cardReady.value && !!app.tag),
    loading: computed(() => state.loading || app.tagLoading),
    productName: computed(() => app.tag?.version.productName ?? null),
    uid: tagUid,
    uidRandom: computed(() => !!app.tag?.randomIdLikely),
    keys: computed(() => state.keyStates[0]),
    keyStates: computed(() => state.keyStates),
    keysNote: computed(() => state.keysNote),
    cryptoMode: computed(() => state.cryptoMode ?? app.tag?.cryptoMode ?? null),
    link,
    linkNote: computed(() => state.linkNote ?? (state.ndef ? null : state.files[2].settingsNote)),
    writeProtection: computed(() => writeProtectionOf(state.files[2].settings)),
    genuine: computed(() => state.genuine),
    checkingGenuine: computed(() => state.checkingGenuine),
    genuineNote: computed(() => state.genuineNote),
    fileSettings: computed(() => state.files[2].settings),
    ndef: computed(() => state.ndef),
    files: computed(() => state.files),
    counter: computed(() => state.counter),
    counterWith: computed(() => state.counterWith),
    counterNote: computed(() => state.counterNote),
    tagTamper: isTagTamper,
    tt: computed(() => state.tt),
    ttWith: computed(() => state.ttWith),
    ttSw: computed(() => state.ttSw),
    ttNote: computed(() => state.ttNote),
    stale: computed(() => state.stale),
  }),
) as Readonly<TagSummary>;

let installed = false;

/** Starts the automatic read on tag arrival, the re-reads and the reset on removal (once, for the app's lifetime). */
function install(): void {
  if (installed) return;
  installed = true;
  effectScope(true).run(() => {
    watch(() => app.cardGeneration, reset);
    api.onTagChange((change, detail) => {
      state.stale = true;
      if (detail.keyNo !== undefined) state.keyStates[detail.keyNo] = 'unknown';
      else if (change === 'keys') {
        state.keyStates = state.keyStates.map(() => 'unknown');
        state.keysNote = null;
        state.cryptoMode = null;
      }
      scheduleAutoRefresh();
    });
    api.onAuthOutcome(learnFromAuth);
    // A dialog starts from what is on the tag now, and the chip shows what it changed once it closes.
    watch(
      () => [app.modal?.id ?? null, app.taskRun, app.drawer, app.authOpen],
      () => {
        // Never while a dialog is in the middle of its own commands (app.modal.busy).
        if (state.stale && ((app.modal && !app.modal.busy) || idle())) void refresh();
        // Back on the chip after a key was unlocked elsewhere: read what that key opens.
        else if (idle() && app.session && !state.loading) void readContents();
      },
    );
    // Unlocking or locking a key changes what can be read; only on the chip screen (a dialog owns the tag meanwhile).
    watch(
      () => app.session?.keyNo ?? null,
      (k, old) => {
        if (k === old || !app.tag) return;
        if (k === null) {
          // Locked again: forget what only an unknown key could read (no command needed).
          for (const n of FILE_NUMBERS) {
            if (typeof state.files[n].readWith === 'number' && !keptWithKnownKey(n)) {
              setFile(n, { data: null, readWith: null, template: false });
              if (n === 2) state.ndef = null;
            }
          }
          if (typeof state.counterWith === 'number') {
            state.counter = null;
            state.counterWith = null;
          }
          // The link was read inside the session (placeholders): read it again like a phone.
          if (state.files[2].template && idle() && !state.loading) void readContents();
          return;
        }
        if (idle() && !state.loading) void readContents();
      },
    );
    watch(
      () => app.tag,
      (t, old) => {
        if (t && !old && !manualRefresh) void readDetails();
      },
      { immediate: true },
    );
  });
}

/** The shared tag summary and its actions. Safe to call from any component. */
export function useTagSummary() {
  install();
  return { summary, refresh, refreshFull, checkKeys, checkKey, checkGenuine, noteKeys, readContents, readWithKnownKeys, readCounterNow, readTtNow, holdTag };
}
