// Helpers for the "Set up SDM" task: the fixed recipe it applies, checks on the
// URL template the user types, the keys it uses and plain-language messages for
// each way the set-up can fail.
//
// The recipe (file 2, the link file):
//   link     = the user's URL template with {PICC} and {MAC} placed where they want
//              (any parameter names, query or path), e.g. https://example.com/t?p={PICC}&c={MAC}
//   {PICC}   = encrypted UID and read counter, key 1 (SDMMetaRead)
//   {MAC}    = SDMMAC over the link text before it, key 2 (SDMFileRead); the MAC input starts right after
//              the abbreviated "https://" prefix, so nobody can change the address without breaking the check
//   counter  = only inside {PICC}; reading it on its own (GetFileCounters) needs key 1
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

/** Example template shown as the placeholder of the URL field. */
export const TEMPLATE_EXAMPLE = 'https://verify.example.com/t?p={PICC}&c={MAC}';

/** The template request for a URL template (see the recipe above). */
export function templateInput(template: string): SunTemplateInput {
  return {
    urlTemplate: template.trim(),
    metaReadKey: LINK_KEYS.picc,
    fileReadKey: LINK_KEYS.mac,
    ctrRetKey: LINK_KEYS.picc,
    readCtrLimit: null,
    access: { ...LINK_ACCESS },
    commMode: 'plain',
  };
}

/** A plain problem with the typed URL template, or null when it can be used. */
export function addressProblem(raw: string): string | null {
  const v = raw.trim();
  if (!v) return 'Required';
  if (/\s/.test(v)) return 'No spaces';
  if (!/^https?:\/\//i.test(v)) return 'Must start with https://';
  if (v.includes('#')) return 'No # fragment';
  const tokens = v.match(/\{[^}]*\}?/g) ?? [];
  const other = tokens.find((t) => t !== '{PICC}' && t !== '{MAC}');
  if (other) return `Only {PICC} and {MAC} here (${other}: use File 02 expert)`;
  const picc = tokens.filter((t) => t === '{PICC}').length;
  const mac = tokens.filter((t) => t === '{MAC}').length;
  if (picc !== 1 || mac !== 1) return picc === 0 && mac === 0 ? 'Add {PICC} and {MAC}' : '{PICC} and {MAC} once each';
  if (v.indexOf('{MAC}') < v.indexOf('{PICC}')) return '{PICC} before {MAC}';
  if (v.indexOf('{MAC}') === v.indexOf('{PICC}') + '{PICC}'.length) return 'Something between {PICC} and {MAC}';
  let url: URL;
  try {
    url = new URL(fillTemplate(v, '0'.repeat(32), '0'.repeat(16)));
  } catch {
    return 'Invalid address';
  }
  if (!url.hostname.includes('.') && url.hostname !== 'localhost') return 'Invalid address';
  return null;
}

/** The template with its codes filled in. */
export function fillTemplate(template: string, picc: string, mac: string): string {
  return template.trim().replace('{PICC}', picc).replace('{MAC}', mac);
}

/** Uppercase hex string of `bytes` random bytes. Used only for example links, never for keys. */
export function randomHex(bytes: number): string {
  const b = new Uint8Array(bytes);
  crypto.getRandomValues(b);
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('').toUpperCase();
}

/** A realistic example of the link a phone opens, with made-up codes. */
export function exampleLink(template: string): string {
  return fillTemplate(template, randomHex(16), randomHex(8));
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
    return 'C needs a key other than Key 0: use File 02 expert';
  }
  const canWrite = [write, readWrite].some((c) => c === FREE || c === LINK_KEYS.master);
  if (!canWrite) {
    return write === NEVER && readWrite === NEVER
      ? 'W: Never'
      : 'W needs a key other than Key 0: use File 02 expert';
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
  return plainErrorWith(err, 'NDEF may be partly written. Try again.');
}

/**
 * Message when turning on the changing code fails after the new link was written.
 * `wasSecure` = the tag already had a secure link before.
 */
export function settingsFailure(e: unknown, wasSecure: boolean): string {
  const err = toAppError(e);
  const now = wasSecure ? 'PICC / MAC invalid until done.' : 'PICC / MAC are zeros until done.';
  if (nothingChanged(err)) {
    return `${plainErrorWith(err, 'NDEF written, SDM not on.')} ${now} Try again.`;
  }
  return `${plainErrorWith(err, 'NDEF written, SDM state unknown.')} ${now} Try again (safe to repeat).`;
}
