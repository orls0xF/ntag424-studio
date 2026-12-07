// State of the chip screen, on top of the shared tag summary (src/state/summary.ts,
// which does all the reading) and the app state (src/state/app.ts).
//
//   chip.selected      the part shown in the inspector ('identity' | 'counter' | 'settings' | 'file:1..3' | 'key:0..4'), or null
//   chip.hoveredKey    key under the pointer: the traces show what it opens
//   chip.wave          bumped (throttled) for every command sent to the tag: the antenna runs a wave
//   chip.view[n]       'text' | 'hex': how file n's content is shown
//   select(part) / hoverKey(n)
//   activeKey          the unlocked key (one at a time), from the session
//   fileViews[n]       everything a drawer / inspector needs about file n (rules, readability, content, fill)
//   keyStates[n]       'factory' | 'custom' | 'unknown' | 'checking'
//   keyOpens[n]        what key n opens: [{ id, label, part }]
//   allowFor(conds)    'free' | 'unlocked' | 'locked' | 'never' | 'unknown' for an action needing any of conds
//   canDo(conds)       true when a tag is present and allowFor is 'free' or 'unlocked'
//   unlock(n, keyRef)  one authentication attempt (one wrong try when it fails); lockAgain()
//   reread()           read the tag again (read-only); holdTag(fn) to run several commands without a re-read in between
//   readTapCounter()   read the tap counter now; checkGenuine() NXP originality check
//
// The tag is read again automatically after every command that may change it
// (api.onTagChange), as soon as nothing else is talking to the tag.

import { computed, reactive } from 'vue';
import * as api from '../lib/api';
import type { AccessCond, FileSettings, KeyRef } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { hexToBytes } from '../lib/hex';
import { toAppError } from '../lib/errors';
import { plainError } from '../lib/plainErrors';
import { app, call, syncSession } from '../state/app';
import { FILE_NUMBERS, useTagSummary, type FileNo, type FileSnapshot, type KeysState } from '../state/summary';
import { KEY_NUMBERS, RIGHT_LABELS, RIGHTS, isKeyNo, keyLabel, keysOf, whoLabel, type KeyNo, type Right } from './keys';
import { describeContent, type ContentView } from './content';

export type { FileNo, KeyNo };

/** A part of the chip that can be selected (and shown in the inspector). */
export type ChipPart = 'identity' | 'counter' | 'settings' | `file:${FileNo}` | `key:${KeyNo}`;
/** Kind of a part, for the inspector registry. */
export type PartKind = 'identity' | 'counter' | 'settings' | 'file' | 'key';

/** Kind of a part: 'file:2' → 'file'. */
export function partKind(p: ChipPart): PartKind {
  return p.startsWith('file:') ? 'file' : p.startsWith('key:') ? 'key' : (p as PartKind);
}
/** File number of a 'file:N' part, else null. */
export function partFile(p: ChipPart | null): FileNo | null {
  return p?.startsWith('file:') ? (Number(p.slice(5)) as FileNo) : null;
}
/** Key number of a 'key:N' part, else null. */
export function partKey(p: ChipPart | null): KeyNo | null {
  return p?.startsWith('key:') ? (Number(p.slice(4)) as KeyNo) : null;
}

const { summary, refresh, refreshFull, readContents, readCounterNow, holdTag, checkGenuine } = useTagSummary();
export { summary, holdTag, checkGenuine };

/** Reads the tap counter now (free, or with the unlocked key). */
export function readTapCounter(): Promise<number | null> {
  return readCounterNow();
}

export const chip = reactive({
  selected: null as ChipPart | null,
  hoveredKey: null as KeyNo | null,
  /** Bumped for each command sent to the tag (at most every ~0.4 s): the antenna runs a wave. */
  wave: 0,
  /** How each file's content is shown. */
  view: { 1: 'text', 2: 'text', 3: 'text' } as Record<FileNo, 'text' | 'hex'>,
});

/** Selects a part (or clears the selection with null). */
export function select(part: ChipPart | null): void {
  chip.selected = part;
}

/** Sets the key under the pointer (null when it leaves): traces show what it opens. */
export function hoverKey(n: KeyNo | null): void {
  chip.hoveredKey = n;
}

/** A tag is on the reader. */
export const present = computed(() => summary.present);

/** The unlocked key, or null. The tag works with one key at a time. */
export const activeKey = computed<KeyNo | null>(() => {
  const k = app.session?.keyNo;
  return isKeyNo(k) ? k : null;
});

/** What can be done with an action that needs any of `conds`, given the unlocked key. */
export type Allow = 'free' | 'unlocked' | 'locked' | 'never' | 'unknown';

/** How an action that needs any of `conds` stands now (null/undefined = rules not known yet). */
export function allowFor(conds: AccessCond | readonly AccessCond[] | null | undefined): Allow {
  if (conds === null || conds === undefined) return 'unknown';
  const list = Array.isArray(conds) ? conds : [conds as AccessCond];
  if (list.includes(FREE)) return 'free';
  const keys = keysOf(list);
  if (!keys.length) return list.includes(NEVER) ? 'never' : 'unknown';
  return activeKey.value !== null && keys.includes(activeKey.value) ? 'unlocked' : 'locked';
}

/** True when a tag is present and an action needing any of `conds` is allowed now. */
export function canDo(conds: AccessCond | readonly AccessCond[] | null | undefined): boolean {
  const a = allowFor(conds);
  return present.value && (a === 'free' || a === 'unlocked');
}

/** Name and purpose of each file, in plain words. */
export const FILE_META: Record<FileNo, { name: string; purpose: string; title: string }> = {
  1: { name: 'Card info', purpose: 'Tells phones where the link is', title: 'File 1 · Card info' },
  2: { name: 'Link', purpose: 'What a phone opens when it taps the tag', title: 'File 2 · Link' },
  3: { name: 'Private data', purpose: 'Your own data, kept behind keys', title: 'File 3 · Private data' },
};

/** Everything a file drawer or the file inspector needs. */
export interface FileView {
  fileNo: FileNo;
  meta: (typeof FILE_META)[FileNo];
  snapshot: FileSnapshot;
  settings: FileSettings | null;
  /** Condition of each permission, null while the rules are not known. */
  rights: Record<Right, AccessCond | null>;
  /** Conditions that allow reading (Read or Read & write). */
  readConds: AccessCond[] | null;
  /** Conditions that allow writing (Write or Read & write). */
  writeConds: AccessCond[] | null;
  /** 'Anyone', 'Key 2 or Key 3', 'Nobody'… */
  readWho: string;
  writeWho: string;
  /**
   * How the content stands:
   *  'loading'  not read yet
   *  'open'     read and shown (free, or with the unlocked key)
   *  'locked'   reading needs a key that is not unlocked (locked plate)
   *  'never'    nobody can ever read it
   *  'error'    could not be read (see snapshot.dataNote)
   *  'absent'   no tag
   */
  contentState: 'loading' | 'open' | 'locked' | 'never' | 'error' | 'absent';
  /** Unlocked key that opened the content, or null when anyone can read it. */
  openedWith: KeyNo | null;
  /** The rules can never change and the content can never be written: "Locked forever". */
  sealed: boolean;
  /** Bytes in use / file size (null when not known). */
  used: number | null;
  size: number | null;
  /** Decoded content (text and hex), null when not readable. */
  content: ContentView | null;
}

function rightsOf(fs: FileSettings | null): Record<Right, AccessCond | null> {
  return {
    read: fs?.access.read ?? null,
    write: fs?.access.write ?? null,
    readWrite: fs?.access.readWrite ?? null,
    change: fs?.access.change ?? null,
  };
}

function fileView(n: FileNo): FileView {
  const snap = summary.files[n];
  const fs = snap.settings;
  const rights = rightsOf(fs);
  const readConds = fs ? [fs.access.read, fs.access.readWrite] : null;
  const writeConds = fs ? [fs.access.write, fs.access.readWrite] : null;
  const allow = allowFor(readConds);
  let contentState: FileView['contentState'];
  if (!summary.present) contentState = 'absent';
  else if (!fs) contentState = snap.settingsNote ? 'error' : 'loading';
  else if (allow === 'never') contentState = 'never';
  else if (allow === 'locked') contentState = 'locked';
  else if (snap.data !== null) contentState = 'open';
  else if (snap.dataNote) contentState = 'error';
  else contentState = 'loading';
  const content = snap.data !== null && contentState === 'open' ? describeContent(n, hexToBytes(snap.data), fs, snap.template) : null;
  const sealed = !!fs && fs.access.change === NEVER && fs.access.write === NEVER && fs.access.readWrite === NEVER;
  return {
    fileNo: n,
    meta: FILE_META[n],
    snapshot: snap,
    settings: fs,
    rights,
    readConds,
    writeConds,
    readWho: readConds ? whoLabel(readConds) : '…',
    writeWho: writeConds ? whoLabel(writeConds) : '…',
    contentState,
    openedWith: typeof snap.readWith === 'number' && isKeyNo(snap.readWith) ? snap.readWith : null,
    sealed,
    used: content?.used ?? null,
    size: fs?.size ?? null,
    content,
  };
}

/** The three files, ready to draw. */
export const fileViews = computed<Record<FileNo, FileView>>(() => ({ 1: fileView(1), 2: fileView(2), 3: fileView(3) }));

/** What is known about each key slot. */
export const keyStates = computed<readonly KeysState[]>(() => summary.keyStates);

/** One thing a key opens. `id` matches the `data-trace` id of the badge or action that shows it. */
export interface Opening {
  id: string;
  label: string;
  part: ChipPart;
}

/** What each key opens, from the rules read on the tag (empty while they are not known). */
export const keyOpens = computed<Record<KeyNo, Opening[]>>(() => {
  const out: Record<KeyNo, Opening[]> = { 0: [], 1: [], 2: [], 3: [], 4: [] };
  for (const n of FILE_NUMBERS) {
    const fs = summary.files[n].settings;
    if (!fs) continue;
    for (const r of RIGHTS) {
      const c = fs.access[r];
      if (isKeyNo(c)) out[c].push({ id: `file:${n}:${r}`, label: `${RIGHT_LABELS[r].long} of ${FILE_META[n].name.toLowerCase()}`, part: `file:${n}` });
    }
    if (n === 2 && fs.sdmEnabled && fs.sdm) {
      const s = fs.sdm;
      if (isKeyNo(s.metaRead)) out[s.metaRead].push({ id: 'file:2:picc', label: 'Makes the hidden tag ID and count in the link (p=)', part: 'file:2' });
      if (isKeyNo(s.fileRead)) out[s.fileRead].push({ id: 'file:2:mac', label: 'Makes the signature in the link (c=)', part: 'file:2' });
      if (isKeyNo(s.ctrRet)) out[s.ctrRet].push({ id: 'counter:read', label: 'Reads the tap counter', part: 'counter' });
    }
  }
  out[0].push({ id: 'keys:replace', label: 'Replaces any key, including itself', part: 'key:0' });
  out[0].push({ id: 'settings:change', label: 'Changes the chip settings', part: 'settings' });
  return out;
});

/** Result of one unlock attempt. */
export type UnlockResult = { ok: true } | { ok: false; wrongKey: boolean; message: string };

/**
 * Unlocks a key: one authentication attempt with `key` (factory, vault or
 * typed). Any key unlocked before is locked (one key at a time). A refused key
 * counts as one wrong try on the tag. Once unlocked, what the key opens is read
 * automatically.
 */
export async function unlock(keyNo: KeyNo, key: KeyRef): Promise<UnlockResult> {
  try {
    await call(() => api.auth(keyNo, key));
    await syncSession();
    return { ok: true };
  } catch (e) {
    const err = toAppError(e);
    const wrongKey = err.sw === 0x91ae;
    return {
      ok: false,
      wrongKey,
      message: wrongKey ? `The tag refused this key: it is not ${keyNo === 0 ? 'the master key' : keyLabel(keyNo)}. That counted as one wrong try.` : plainError(e),
    };
  }
}

/** Locks the unlocked key again (ends the session). What only it could read is hidden again. */
export async function lockAgain(): Promise<void> {
  try {
    await call(() => api.authLogout());
  } catch {
    /* the session is gone anyway */
  }
  await syncSession();
}

/** Reads the tag again (read-only). Keeps the unlocked key unless `full`. */
export function reread(opts: { full?: boolean } = {}): Promise<void> {
  return opts.full ? refreshFull() : refresh();
}

/** Reads what the unlocked key opens (after unlocking from somewhere else). */
export function rereadContents(): Promise<void> {
  return readContents();
}

let installed = false;
let lastWave = 0;
let waveTimer: ReturnType<typeof setTimeout> | null = null;

function bumpWave() {
  const now = performance.now();
  if (now - lastWave >= 420) {
    lastWave = now;
    chip.wave += 1;
  } else if (!waveTimer) {
    waveTimer = setTimeout(() => {
      waveTimer = null;
      lastWave = performance.now();
      chip.wave += 1;
    }, 420 - (now - lastWave));
  }
}

/** Starts the chip screen's listeners (once): the antenna wave on every command, selection reset on a new tag. */
export function installChip(): void {
  if (installed) return;
  installed = true;
  void api.onApduLog((e) => {
    if (e.direction === 'out') bumpWave();
  });
}

/** All key numbers (for v-for). */
export { KEY_NUMBERS };
