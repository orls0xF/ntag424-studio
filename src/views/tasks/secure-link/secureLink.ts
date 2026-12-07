// Helpers for the "Set up a secure link" task: the fixed recipe it applies,
// checks on the web address the user types, the keys it uses and plain-language
// messages for each way the set-up can fail.
//
// The recipe (file 2, the link file):
//   link     = <base address> + "?p={PICC}&c={MAC}"  ("&" instead of "?" when the address already has a query)
//   p        = encrypted serial number and tap counter, key 1 (SDMMetaRead)
//   c        = signature over the whole link text, key 2 (SDMFileRead); the MAC input starts right after the
//              abbreviated "https://" prefix, so nobody can change the address without breaking the check
//   counter  = only inside p; reading it on its own (GetFileCounters) needs key 1
//   access   = read free, write / read&write / change need key 0 (not locked: locking is a separate task)

import type { AccessRights, AppError, FileSettings, KeyRef, SunTemplateInput } from '../../../lib/types';
import { FREE, NEVER } from '../../../lib/fileSettings';
import { toAppError } from '../../../lib/errors';
import { plainErrorWith } from '../../../lib/plainErrors';

/** Key numbers used by the secure link. */
export const LINK_KEYS = { master: 0, picc: 1, mac: 2 } as const;

/** Access rights of the link file after the set-up. */
export const LINK_ACCESS: AccessRights = { read: FREE, write: LINK_KEYS.master, readWrite: LINK_KEYS.master, change: LINK_KEYS.master };

/** Size of the link file when its settings are not known yet (NTAG 424 DNA: 256 bytes). */
export const DEFAULT_FILE_SIZE = 256;

/** Query added to the base address: p = encrypted tag data, c = signature. */
export function linkQuery(base: string): string {
  const sep = base.endsWith('?') || base.endsWith('&') ? '' : base.includes('?') ? '&' : '?';
  return `${sep}p={PICC}&c={MAC}`;
}

/** The template request for a base address (see the recipe above). */
export function templateInput(base: string): SunTemplateInput {
  return {
    urlTemplate: base + linkQuery(base),
    metaReadKey: LINK_KEYS.picc,
    fileReadKey: LINK_KEYS.mac,
    ctrRetKey: LINK_KEYS.picc,
    readCtrLimit: null,
    access: { ...LINK_ACCESS },
    commMode: 'plain',
  };
}

/** A plain problem with the typed web address, or null when it can be used. */
export function addressProblem(raw: string): string | null {
  const v = raw.trim();
  if (!v) return 'Enter your verification URL';
  if (/\s/.test(v)) return 'No spaces allowed';
  if (!/^https?:\/\//i.test(v)) return 'Must start with https://';
  if (/[{}]/.test(v)) return 'No { or } allowed';
  if (v.includes('#')) return 'Remove the # part (codes go at the end)';
  let url: URL;
  try {
    url = new URL(v);
  } catch {
    return 'Invalid address';
  }
  if (!url.hostname.includes('.') && url.hostname !== 'localhost') return 'Invalid address';
  const params = new URLSearchParams(url.search);
  if (params.has('p') || params.has('c')) return 'Remove p= and c= (added automatically)';
  return null;
}

/** Uppercase hex string of `bytes` random bytes. Used only for example links, never for keys. */
export function randomHex(bytes: number): string {
  const b = new Uint8Array(bytes);
  crypto.getRandomValues(b);
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('').toUpperCase();
}

/** A realistic example of the link a phone opens, with made-up codes. */
export function exampleLink(base: string): string {
  return base + linkQuery(base).replace('{PICC}', randomHex(16)).replace('{MAC}', randomHex(8));
}

/** Which keys the set-up uses: the user's own keys from the vault, or the factory keys (testing only). */
export type KeyMode = 'own' | 'factory';

/** Key reference for key `keyNo` of the tag `uid` in the given mode. */
export function keyRef(mode: KeyMode, uid: string | null, keyNo: number): KeyRef {
  return mode === 'own' && uid ? { kind: 'vault', uid, keyNo } : { kind: 'default' };
}

/** Why the link file cannot be set up with the master key, or null when it can. */
export function fileBlocker(fs: FileSettings | null): string | null {
  if (!fs) return null;
  const { write, readWrite, change } = fs.access;
  if (change === NEVER) return 'Locked forever';
  if (change !== FREE && change !== LINK_KEYS.master) {
    return 'Rules need a key other than Key 0. Use expert tools.';
  }
  const canWrite = [write, readWrite].some((c) => c === FREE || c === LINK_KEYS.master);
  if (!canWrite) {
    return write === NEVER && readWrite === NEVER
      ? 'Link write is Never'
      : 'Link write needs a key other than Key 0. Use expert tools.';
  }
  return null;
}

/** Errors raised before anything reaches the tag, or refused by the tag without a change. */
function nothingChanged(err: AppError): boolean {
  return ['input', 'confirmation_required', 'vault'].includes(err.code) || err.sw === 0x919d || err.sw === 0x91ae;
}

/** Message when opening the connection with the master key fails: nothing was written yet. */
export function authFailure(e: unknown): string {
  return plainErrorWith(e, 'Nothing changed.');
}

/** Message when writing the new link fails. */
export function writeFailure(e: unknown): string {
  const err = toAppError(e);
  if (nothingChanged(err)) return plainErrorWith(err, 'Nothing changed.');
  return plainErrorWith(err, 'Link may be partly written. Put the tag back and press Try again.');
}

/**
 * Message when turning on the changing code fails after the new link was written.
 * `wasSecure` = the tag already had a secure link before.
 */
export function settingsFailure(e: unknown, wasSecure: boolean): string {
  const err = toAppError(e);
  const now = wasSecure ? 'Checks fail until finished.' : 'Codes are zeros until finished.';
  if (nothingChanged(err)) {
    return `${plainErrorWith(err, 'Link written, SUN not enabled.')} ${now} Press Try again.`;
  }
  return `${plainErrorWith(err, 'Link written, SUN state unknown.')} ${now} Put the tag back and press Try again (safe to repeat).`;
}
