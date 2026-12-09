// Helpers for the "Set up SDM" task: the recipe it applies (simple defaults,
// every value editable in the URL step), the URL template check, and
// plain-language messages for each way the set-up can fail.
//
// Default recipe (file 2, the NDEF file):
//   link     = the user's URL template with tokens ({PICC} {MAC} {UID} {CTR} {ENC:n} {MACSTART}) where they want
//   {PICC}   = encrypted UID and read counter, Key 1 (SDMMetaRead)
//   {MAC}    = SDMMAC, Key 2 (SDMFileRead); MAC input from the start of the URL text unless {MACSTART}
//   CtrRet   = Key 1, no read-counter limit, comm mode Plain
//   access   = R Anyone, W / RW / C Key 0
// The Rust builder (sun::build_template) is the judge of what the chip allows:
// its errors are shown as they are.

import type { AccessRights, AppError, CommMode, FileSettings, SunTemplateInput } from '../../../lib/types';
import { FREE, NEVER, ttInEnc } from '../../../lib/fileSettings';
import { toAppError } from '../../../lib/errors';
import { plainErrorWith } from '../../../lib/plainErrors';
import { sdmDefaults } from '../../../state/settings';
import { splitUri, uriFile } from '../../../lib/ndef';
import { linkTemplate } from '../../../lib/secureLink';

/** Everything the set-up applies besides the URL template. */
export interface Recipe {
  picc: number;
  mac: number;
  ctrRet: number;
  readCtrLimit: number | null;
  commMode: CommMode;
  access: AccessRights;
}

/** The defaults (Settings → Set up SDM defaults). */
export function defaultRecipe(current: FileSettings | null = null): Recipe {
  // A tag that already has SDM: start from what it has, so only what you change changes.
  if (current?.sdmEnabled && current.sdm) {
    const c = current.sdm;
    return { picc: c.metaRead, mac: c.fileRead, ctrRet: c.ctrRet, readCtrLimit: c.readCtrLimitEnabled ? c.readCtrLimit : null, commMode: current.commMode, access: { ...current.access } };
  }
  const d = sdmDefaults.value;
  return { picc: d.piccKey, mac: d.macKey, ctrRet: d.ctrRetKey, readCtrLimit: null, commMode: d.commMode, access: { read: d.read, write: d.write, readWrite: d.readWrite, change: d.change } };
}

/**
 * Template of the tag's current secure link (`url` as read, with its codes), to
 * start from it; null without one. Keeps where the tag starts the MAC input:
 * {MACSTART} unless it is the builder's default (right after the URI prefix).
 */
export function tagTemplate(url: string | null, fs: FileSettings | null): string | null {
  if (!url) return null;
  const sdm = fs?.sdm;
  const { textStart } = uriFile(url);
  const pos = (off: number) => url.length - splitUri(url).text.length + (off - textStart);
  // Markers inserted from the end so earlier positions stay valid: [index, text, chars replaced].
  const marks: [number, string, number][] = [];
  if (sdm?.macInputOffset != null && sdm.macOffset != null && sdm.macInputOffset !== textStart) marks.push([pos(sdm.macInputOffset), '{MACSTART}', 0]);
  // TagTamper status mirrored in plain (2 ASCII chars) becomes {TT} again.
  if (sdm?.ttStatus && sdm.ttStatusOffset != null && !ttInEnc(sdm)) marks.push([pos(sdm.ttStatusOffset), '{TT}', 2]);
  let out = url;
  for (const [at, text, n] of marks.sort((x, y) => y[0] - x[0])) {
    if (at >= 0 && at + n <= out.length) out = out.slice(0, at) + text + out.slice(at + n);
  }
  return linkTemplate(out, true);
}

/** Size of the NDEF file when its settings are not known yet (NTAG 424 DNA: 256 bytes). */
export const DEFAULT_FILE_SIZE = 256;

/** Example template shown as the placeholder of the URL field. */
export const TEMPLATE_EXAMPLE = 'https://…{PICC}…{MAC}';

/** The template request for a URL template and a recipe. */
export function templateInput(template: string, r: Recipe): SunTemplateInput {
  return {
    urlTemplate: template.trim(),
    metaReadKey: r.picc,
    fileReadKey: r.mac,
    ctrRetKey: r.ctrRet,
    readCtrLimit: r.readCtrLimit,
    access: { ...r.access },
    commMode: r.commMode,
  };
}

/** A problem with the typed URL template the builder would not explain, or null. */
export function addressProblem(raw: string): string | null {
  const v = raw.trim();
  if (!v) return 'Required';
  if (/\s/.test(v)) return 'No spaces';
  return null;
}

/** Why the NDEF file cannot be set up at all, or null when it can. */
export function fileBlocker(fs: FileSettings | null): string | null {
  if (!fs) return null;
  const { write, readWrite, change } = fs.access;
  if (change === NEVER) return 'Locked forever';
  if (write === NEVER && readWrite === NEVER) return 'W: Never';
  return null;
}

const isKey = (c: number) => c >= 0 && c <= 4;

/** Keys that may write the NDEF file now (W, RW), [] when anyone may. */
export function writeKeys(fs: FileSettings | null): number[] {
  if (!fs) return [0];
  const { write, readWrite } = fs.access;
  if (write === FREE || readWrite === FREE) return [];
  return [...new Set([write, readWrite].filter(isKey))];
}

/** The key that may change the settings now (C), null when anyone may. */
export function changeKeyOf(fs: FileSettings | null): number | null {
  if (!fs) return 0;
  return isKey(fs.access.change) ? fs.access.change : null;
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
