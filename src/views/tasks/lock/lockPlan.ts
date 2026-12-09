// Pure helpers of the "Lock forever" task: the new settings of the link file,
// their plain-language before/after description, and the read-back check.
// Nothing here talks to the tag.

import type { AccessCond, FileSettings, FileSettingsInput, KeyRef } from '../../../lib/types';
import type { AppError, VaultEntry } from '../../../lib/types';
import { FREE, NEVER, settingsToInput } from '../../../lib/fileSettings';
import { tagSettingsHex } from '../../../lib/encodedSettings';

/** The file that holds the link (the NDEF file). */
export const LINK_FILE = 2;

/**
 * The locked version of `fs`: read access, communication mode and every
 * secure-link setting stay exactly as they are; write, read-write and change
 * become "never". A deep copy, safe to pass to the backend.
 */
export function buildLockInput(fs: FileSettings): FileSettingsInput {
  const input = settingsToInput(fs);
  return {
    commMode: input.commMode,
    access: { read: input.access.read, write: NEVER, readWrite: NEVER, change: NEVER },
    sdmEnabled: input.sdmEnabled,
    sdm: input.sdm ? { ...input.sdm } : null,
  };
}

/** True when nobody can ever rewrite the link or change the settings again. */
export function isFullyLocked(fs: Pick<FileSettings, 'access'>): boolean {
  const { write, readWrite, change } = fs.access;
  return write === NEVER && readWrite === NEVER && change === NEVER;
}

/** True when the settings can no longer be changed (even if the link may still be rewritable). */
export function settingsFrozen(fs: Pick<FileSettings, 'access'>): boolean {
  return fs.access.change === NEVER;
}

/** True when the tag holds exactly the planned settings (`plannedHex`: from the Rust encoder, file_settings_encode). */
export function matchesPlan(fs: FileSettings, plannedHex: string): boolean {
  return tagSettingsHex(fs) === plannedHex.toUpperCase();
}

/** The key number that must be used to change the settings, or null when none is needed (free) or possible (never). */
export function changeKeyNo(fs: Pick<FileSettings, 'access'>): number | null {
  const c = fs.access.change;
  return c >= 0 && c <= 4 ? c : null;
}

/** Plain name of one of the tag's keys. */
export function keyName(n: number): string {
  return `Key ${n}`;
}

/** "Who can …" in plain words for one access condition. */
export function whoCan(c: AccessCond): string {
  if (c === FREE) return 'Anyone';
  if (c === NEVER) return 'Never';
  if (c >= 0 && c <= 4) return keyName(c);
  return 'Unknown';
}

/** "Who can …" for a pair of conditions where either one is enough (e.g. write or read-write). */
export function whoCanEither(a: AccessCond, b: AccessCond): string {
  if (a === FREE || b === FREE) return 'Anyone';
  const keys = [...new Set([a, b].filter((c) => c >= 0 && c <= 4))].sort();
  if (!keys.length) return 'Never';
  return keys.map(keyName).join(' or ');
}

/** One row of the plain before/after table. */
export interface PlainRow {
  what: string;
  before: string;
  after: string;
  changed: boolean;
}

/** The plain before/after description of locking `fs` into `planned`. */
export function plainRows(fs: FileSettings, planned: FileSettingsInput): PlainRow[] {
  const a = fs.access;
  const p = planned.access;
  const link = (on: boolean) => (on ? 'on' : 'off');
  const rows: PlainRow[] = [
    { what: 'W · RW', before: whoCanEither(a.write, a.readWrite), after: whoCanEither(p.write, p.readWrite), changed: true },
    { what: 'C', before: whoCan(a.change), after: whoCan(p.change), changed: true },
    { what: 'R', before: whoCanEither(a.read, a.readWrite), after: whoCan(p.read), changed: false },
    { what: 'SDM', before: link(fs.sdmEnabled), after: link(planned.sdmEnabled), changed: false },
  ];
  for (const r of rows) r.changed = r.before !== r.after;
  return rows;
}

/** True when a backend error says the change itself was accepted and only the read-back failed. */
export function changeAccepted(err: AppError): boolean {
  return /was accepted by the tag/i.test(err.message);
}

/** True when the vault holds a usable (active or pending) record of key `keyNo` for `uid`. */
export function vaultHasKey(entries: VaultEntry[], uid: string | null, keyNo: number): boolean {
  if (!uid) return false;
  return !!entries.find((e) => e.uid === uid)?.keys.some((k) => k.keyNo === keyNo && (k.status === 'active' || k.status === 'pending'));
}

/** The key to use for `keyNo`: the vault record when there is one, else the factory key. */
export function keyRefFor(entries: VaultEntry[], uid: string | null, keyNo: number): KeyRef {
  return uid && vaultHasKey(entries, uid, keyNo) ? { kind: 'vault', uid, keyNo } : { kind: 'default' };
}

/** Which key the task will use to open the tag for the change. */
export type KeyPlan =
  | { kind: 'none' }
  | { kind: 'vault'; keyNo: number }
  | { kind: 'factory'; keyNo: number }
  | { kind: 'unlock'; keyNo: number }
  | { kind: 'missing'; keyNo: number; reason: string };
