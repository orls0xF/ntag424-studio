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
import { isCardGone, toAppError } from '../../../lib/errors';
import { plainError } from '../../../lib/plainErrors';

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
  if (!v) return 'Type the web address of your checking page.';
  if (/\s/.test(v)) return 'A web address cannot contain spaces.';
  if (!/^https?:\/\//i.test(v)) return 'Start the address with https://';
  if (/[{}]/.test(v)) return 'The address cannot contain { or }.';
  if (v.includes('#')) return 'Remove the part after # : the codes must be at the end of the address.';
  let url: URL;
  try {
    url = new URL(v);
  } catch {
    return 'This is not a valid web address.';
  }
  if (!url.hostname.includes('.') && url.hostname !== 'localhost') return 'This is not a valid web address.';
  const params = new URLSearchParams(url.search);
  if (params.has('p') || params.has('c')) return 'Remove p= and c= from the address: the app adds them for you.';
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
  if (change === NEVER) return 'This tag is locked forever, so its link can never be changed.';
  if (change !== FREE && change !== LINK_KEYS.master) {
    return 'The link on this tag is protected by a key other than the master key. Use the expert tools of the Link file on the chip to change it.';
  }
  const canWrite = [write, readWrite].some((c) => c === FREE || c === LINK_KEYS.master);
  if (!canWrite) {
    return write === NEVER && readWrite === NEVER
      ? 'The link on this tag can never be rewritten.'
      : 'The link on this tag can only be rewritten with a key other than the master key. Use the expert tools of the Link file on the chip to change it.';
  }
  return null;
}

/** Errors raised before anything reaches the tag, or refused by the tag without a change. */
function nothingChanged(err: AppError): boolean {
  return ['input', 'confirmation_required', 'vault'].includes(err.code) || err.sw === 0x919d || err.sw === 0x91ae;
}

/** Message when opening the connection with the master key fails: nothing was written yet. */
export function authFailure(e: unknown): string {
  return `${plainError(e)} Nothing on the tag was changed.`;
}

/** Message when writing the new link fails. */
export function writeFailure(e: unknown): string {
  const err = toAppError(e);
  if (nothingChanged(err)) return `${plainError(err)} Nothing on the tag was changed.`;
  const why = isCardGone(err) ? 'The tag moved away while the new link was being written.' : plainError(err);
  return `${why} The link on the tag may now be only partly written, so a phone may open a broken address. Its other settings were not changed. Put the tag back on the reader and press Try again.`;
}

/**
 * Message when turning on the changing code fails after the new link was written.
 * `wasSecure` = the tag already had a secure link before.
 */
export function settingsFailure(e: unknown, wasSecure: boolean): string {
  const err = toAppError(e);
  const now = wasSecure
    ? 'Until this is finished, the codes in the link do not match the new address, so every check fails.'
    : 'Until this is finished, phones open the new address with codes made of zeros, which never pass the check.';
  if (nothingChanged(err)) {
    return `The new address was written, but the changing code could not be turned on: ${plainError(err)} ${now} Press Try again: the app writes the link again and then turns the code on.`;
  }
  const what = isCardGone(err)
    ? 'The new address was written, but the tag moved away while the changing code was being turned on.'
    : `The new address was written, but turning on the changing code failed: ${plainError(err)}`;
  return `${what} The code may or may not be on. ${now} Put the tag back on the reader and press Try again: it is safe to repeat both steps.`;
}
