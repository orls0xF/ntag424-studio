// Design system of the chip screen: one colour per key, used everywhere that
// key is referenced (key ring, permission badges, padlocks on actions, traces),
// plus green for "Anyone" and red for "Never". Colours are CSS variables (see
// chip.css) so both themes can tune them; KEY_COLORS holds the raw hues for
// SVG gradients and docs.
//
//   keyLabel(2)                 'Key 2'        (keyLabel(0) = 'Master key')
//   accessLabel(0xE)            'Anyone'
//   accessColor(2)              'var(--key-2)'           fill / stroke / glow
//   accessInk(2)                'var(--key-2-ink)'       readable text colour on the surfaces
//   whoLabel([2, 3])            'Key 2 or Key 3'
//   opensAttr([2, 0xE])         '2'            value for data-opens (keys only)

import type { AccessCond } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';

/** A key slot of the NTAG 424 DNA. */
export type KeyNo = 0 | 1 | 2 | 3 | 4;
export const KEY_NUMBERS: readonly KeyNo[] = [0, 1, 2, 3, 4];

/** Raw hue of each key (the CSS variables --key-N use the same values in the dark theme). */
export const KEY_COLORS: Record<KeyNo, string> = {
  0: '#F5B83D',
  1: '#4C8DFF',
  2: '#A970FF',
  3: '#2CC7B5',
  4: '#FF6B9A',
};
/** Raw hue of "Anyone" (free access). */
export const ANYONE_COLOR = '#22C55E';
/** Raw hue of "Never". */
export const NEVER_COLOR = '#EF4444';

/** True for 0..4. */
export function isKeyNo(n: unknown): n is KeyNo {
  return typeof n === 'number' && Number.isInteger(n) && n >= 0 && n <= 4;
}

/** Name of a key slot: 'Master key' for key 0, 'Key N' otherwise. */
export function keyLabel(n: number): string {
  return n === 0 ? 'Master key' : `Key ${n}`;
}

/** Short name, always 'Key N' (for tight places such as pills: "Unlocked with: Key 0"). */
export function keyShort(n: number): string {
  return `Key ${n}`;
}

/** Who an access condition lets through: 'Anyone', 'Never' or the key name. */
export function accessLabel(c: AccessCond): string {
  if (c === FREE) return 'Anyone';
  if (c === NEVER) return 'Never';
  if (isKeyNo(c)) return keyShort(c);
  return 'Unknown';
}

/** Fill / stroke colour of an access condition (CSS value). */
export function accessColor(c: AccessCond): string {
  if (c === FREE) return 'var(--access-free)';
  if (c === NEVER) return 'var(--access-never)';
  if (isKeyNo(c)) return `var(--key-${c})`;
  return 'var(--c-subtle)';
}

/** Text colour of an access condition, readable on the theme's surfaces (CSS value). */
export function accessInk(c: AccessCond): string {
  if (c === FREE) return 'var(--access-free-ink)';
  if (c === NEVER) return 'var(--access-never-ink)';
  if (isKeyNo(c)) return `var(--key-${c}-ink)`;
  return 'var(--c-muted)';
}

/** Colour of a key (CSS value). */
export function keyColor(n: number): string {
  return isKeyNo(n) ? `var(--key-${n})` : 'var(--c-subtle)';
}

/** Readable text colour of a key (CSS value). */
export function keyInk(n: number): string {
  return isKeyNo(n) ? `var(--key-${n}-ink)` : 'var(--c-muted)';
}

/** The distinct keys among some access conditions, in order. */
export function keysOf(conds: AccessCond | readonly AccessCond[]): KeyNo[] {
  const list = Array.isArray(conds) ? conds : [conds as AccessCond];
  return [...new Set(list.filter(isKeyNo))].sort((a, b) => a - b);
}

/**
 * Who can do something allowed by any of `conds` (e.g. reading = Read or
 * Read & write): 'Anyone', 'Nobody', 'Key 2' or 'Key 2 or Key 3'.
 */
export function whoLabel(conds: AccessCond | readonly AccessCond[]): string {
  const list = Array.isArray(conds) ? conds : [conds as AccessCond];
  if (list.includes(FREE)) return 'Anyone';
  const keys = keysOf(list);
  if (!keys.length) return 'Nobody';
  return keys.map(keyShort).join(' or ');
}

/**
 * The effective condition among alternatives, for colouring: FREE when any is
 * free, else the lowest key, else NEVER.
 */
export function effectiveCond(conds: AccessCond | readonly AccessCond[]): AccessCond {
  const list = Array.isArray(conds) ? conds : [conds as AccessCond];
  if (list.includes(FREE)) return FREE;
  const keys = keysOf(list);
  return keys.length ? keys[0] : NEVER;
}

/** Value of the `data-opens` attribute (space-separated key numbers) used by the key traces, or undefined. */
export function opensAttr(conds: AccessCond | readonly AccessCond[] | null | undefined): string | undefined {
  if (conds === null || conds === undefined) return undefined;
  const keys = keysOf(conds);
  return keys.length ? keys.join(' ') : undefined;
}

/** Plain words for a permission, e.g. 'Read' → "Who can read the content". */
export const RIGHT_LABELS = {
  read: { short: 'Read', long: 'Read the content' },
  write: { short: 'Write', long: 'Change the content' },
  readWrite: { short: 'Read & write', long: 'Read and change the content' },
  change: { short: 'Change rules', long: 'Change these rules' },
} as const;
/** One of the four permissions of a file. */
export type Right = keyof typeof RIGHT_LABELS;
export const RIGHTS: readonly Right[] = ['read', 'write', 'readWrite', 'change'];
