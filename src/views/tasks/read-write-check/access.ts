// Who can rewrite the link on the tag, and who can change its protection,
// derived from the link file's access rights and put in plain words.

import type { AccessCond, FileSettings } from '../../../lib/types';
import { FREE, NEVER } from '../../../lib/fileSettings';

/** Who can rewrite what is on the tag. */
export type RewriteAccess =
  | { kind: 'anyone' }
  /** Needs a key: `keys` = the W key and the RW key (either one works), `keyNo` = the first. */
  | { kind: 'key'; keyNo: number; keys: number[] }
  /** Rewriting is switched off; `forever` when the protection can never be changed either. */
  | { kind: 'off'; forever: boolean }
  | { kind: 'unknown' };

const isKey = (c: AccessCond) => c >= 0 && c <= 4;

/** Who can rewrite the link file. */
export function rewriteAccess(fs: FileSettings | null): RewriteAccess {
  if (!fs) return { kind: 'unknown' };
  const { write, readWrite, change } = fs.access;
  if (write === FREE || readWrite === FREE) return { kind: 'anyone' };
  const keys = [...new Set([write, readWrite].filter(isKey))];
  if (keys.length) return { kind: 'key', keyNo: keys[0], keys };
  return { kind: 'off', forever: change === NEVER };
}

/** Who can change the protection (access rights) of the link file. */
export function protectionAccess(fs: FileSettings | null): 'anyone' | 'never' | number | null {
  if (!fs) return null;
  const c = fs.access.change;
  if (c === FREE) return 'anyone';
  if (c === NEVER) return 'never';
  return isKey(c) ? c : null;
}

/** "Key N". */
export function keyName(keyNo: number): string {
  return `Key ${keyNo}`;
}
