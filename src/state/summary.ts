// Plain-language summary of the tag on the reader, for Home and the guided tasks.
//
// useTagSummary() returns one shared, reactive summary. It reads the tag only
// with read-only commands (tagInfo, fileGetSettings(2), ndefRead), automatically
// when a tag appears, and resets everything when the tag is removed or replaced.
// The keys check (one authentication attempt with the factory key) and the
// genuine-chip check run only when the user asks for them.
//
// Any command that may change the tag (see api.onTagChange) marks the summary
// stale, wherever it was sent from (guided tasks or Advanced views); a change
// of the master key also forgets the keys result. A stale summary is read again
// when Home or a guided task is shown, never in the middle of another view's work.
//
//   const { summary, refresh, checkKeys, checkGenuine, noteKeys } = useTagSummary();
//   summary.present / summary.keys / summary.link.url …   (readonly, reactive, no .value)

import { computed, effectScope, reactive, readonly, watch } from 'vue';
import * as api from '../lib/api';
import type { FileSettings, NdefReadInfo } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { linkIsDynamic } from '../lib/secureLink';
import { toAppError } from '../lib/errors';
import { plainError } from '../lib/plainErrors';
import { app, call, cardReady, inTask, loadTag, tagUid } from './app';

/** Whether the tag still uses the factory master key. Only known after `checkKeys()` (or a task's `noteKeys`). */
export type KeysState = 'unknown' | 'factory' | 'custom' | 'checking';
/** Who can rewrite the tag's content: anyone, someone with a key, nobody ever, or not known. */
export type WriteProtection = 'open' | 'key' | 'locked' | 'unknown';
/** Result of the genuine NXP chip check. Only known after `checkGenuine()`. */
export type GenuineState = 'unknown' | 'yes' | 'no';

/** What the tag shows to a phone. */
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
  keys: KeysState;
  /** Plain message when the last keys check was inconclusive. */
  keysNote: string | null;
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
}

const state = reactive({
  loading: false,
  keys: 'unknown' as KeysState,
  keysNote: null as string | null,
  genuine: 'unknown' as GenuineState,
  checkingGenuine: false,
  genuineNote: null as string | null,
  fileSettings: null as FileSettings | null,
  ndef: null as NdefReadInfo | null,
  settingsNote: null as string | null,
  linkNote: null as string | null,
  /** Something may have changed on the tag since the last read. */
  stale: false,
});

/** Incremented on reset and on each detail read, so stale results are dropped. */
let readToken = 0;
/** True while refresh() reads the tag info itself (the tag watcher must not read the details twice). */
let manualRefresh = false;
let inflight: Promise<void> | null = null;

function reset(): void {
  readToken += 1;
  state.loading = false;
  state.keys = 'unknown';
  state.keysNote = null;
  state.genuine = 'unknown';
  state.checkingGenuine = false;
  state.genuineNote = null;
  state.fileSettings = null;
  state.ndef = null;
  state.settingsNote = null;
  state.linkNote = null;
  state.stale = false;
}

/** Reads the link file settings and the link (read-only). */
async function readDetails(): Promise<void> {
  if (!cardReady.value) return;
  const token = ++readToken;
  const gen = app.cardGeneration;
  const current = () => token === readToken && gen === app.cardGeneration;
  state.loading = true;
  try {
    try {
      const fs = await call(() => api.fileGetSettings(2));
      if (!current()) return;
      state.fileSettings = fs;
      state.settingsNote = null;
      app.fileSettings = { ...app.fileSettings, 2: fs };
    } catch (e) {
      if (!current()) return;
      state.fileSettings = null;
      state.settingsNote = plainError(e);
    }
    try {
      const info = await call(() => api.ndefRead());
      if (!current()) return;
      state.ndef = info;
      state.linkNote = null;
    } catch (e) {
      if (!current()) return;
      state.ndef = null;
      state.linkNote = toAppError(e).sw === 0x919d ? 'The content is protected by a key, so it cannot be read here.' : plainError(e);
    }
  } finally {
    if (token === readToken) state.loading = false;
  }
}

/**
 * Re-reads the tag with read-only commands: tag info, link file settings and
 * the link. Like a phone tap, reading a secure link moves its tap counter on by one.
 * Keeps the keys and genuine results (they belong to the same physical tag).
 */
function refresh(): Promise<void> {
  if (!cardReady.value) return Promise.resolve();
  inflight ??= (async () => {
    state.stale = false;
    manualRefresh = true;
    try {
      await loadTag();
    } finally {
      manualRefresh = false;
    }
    if (app.tag) await readDetails();
  })().finally(() => {
    inflight = null;
  });
  return inflight;
}

/**
 * Checks whether the master key is still the factory key: one authentication
 * attempt with the factory key, then the session is closed. A wrong-key answer
 * means the tag has its own keys. On a protected tag each check counts as one
 * failed attempt. Returns the new state.
 */
async function checkKeys(): Promise<KeysState> {
  if (!cardReady.value || state.keys === 'checking') return state.keys;
  const gen = app.cardGeneration;
  state.keys = 'checking';
  state.keysNote = null;
  let result: KeysState = 'unknown';
  let note: string | null = null;
  try {
    await call(() => api.auth(0, { kind: 'default' }));
    result = 'factory';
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
    state.keys = result;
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
        ? 'This tag hides its serial number, so the check needs the master key. Use Advanced → Tag details.'
        : 'The tag did not give its signature, so the check could not be done.';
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

/** Lets a task record what it learned about the keys (e.g. 'custom' after changing the master key). */
function noteKeys(keys: Exclude<KeysState, 'checking'>): void {
  state.keys = keys;
  state.keysNote = null;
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
  // A plain link written over a secure one keeps the settings but no longer changes (see lib/secureLink.ts).
  const dynamic = linkIsDynamic(state.fileSettings, ndef?.nlen ?? null);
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
    keys: computed(() => state.keys),
    keysNote: computed(() => state.keysNote),
    link,
    linkNote: computed(() => state.linkNote ?? (state.ndef ? null : state.settingsNote)),
    writeProtection: computed(() => writeProtectionOf(state.fileSettings)),
    genuine: computed(() => state.genuine),
    checkingGenuine: computed(() => state.checkingGenuine),
    genuineNote: computed(() => state.genuineNote),
    fileSettings: computed(() => state.fileSettings),
    ndef: computed(() => state.ndef),
  }),
) as Readonly<TagSummary>;

let installed = false;

/** Starts the automatic read on tag arrival and the reset on removal (once, for the app's lifetime). */
function install(): void {
  if (installed) return;
  installed = true;
  effectScope(true).run(() => {
    watch(() => app.cardGeneration, reset);
    api.onTagChange((change) => {
      state.stale = true;
      if (change === 'keys') {
        state.keys = 'unknown';
        state.keysNote = null;
      }
    });
    // Home and the guided tasks always start from what is on the tag now.
    watch(
      () => [app.view, app.taskRun],
      () => {
        if (state.stale && (app.view === 'home' || inTask.value)) void refresh();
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
  return { summary, refresh, checkKeys, checkGenuine, noteKeys };
}
