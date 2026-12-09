// Where a secure link (SDM) writes its per-tap codes inside the link file, and
// whether the link currently on the tag actually carries them. A tag can keep
// its secure-link settings after a plain link was written over it: the codes
// then land past the end of the link, a phone never sees them and the link no
// longer changes at every tap.

import type { FileSettings, SdmSettings } from './types';
import { sdmRanges } from './fileSettings';

/**
 * File offset of the first byte the tag rewrites at every read (UID, counter,
 * encrypted data or MAC), or null when nothing is mirrored.
 */
export function mirrorStart(sdm: SdmSettings | null): number | null {
  const starts = sdmRanges(sdm).filter((r) => r.len > 0).map((r) => r.start);
  return starts.length ? Math.min(...starts) : null;
}

/**
 * True when the link file changes at every read: SDM is on and at least one
 * mirrored code falls inside the NDEF message (`nlen` bytes after the 2-byte
 * length). With `nlen` unknown, SDM being on is taken as enough.
 */
export function linkIsDynamic(fs: FileSettings | null, nlen: number | null): boolean {
  if (!fs?.sdmEnabled) return false;
  const start = mirrorStart(fs.sdm);
  if (start === null) return false;
  return nlen === null || start < 2 + nlen;
}

/** Where the two SDM codes sit in a link: index range of PICCData (32 hex) and SDMMAC (16 hex after it). */
export interface LinkCodeSpans {
  picc: [number, number];
  mac: [number, number];
}

/**
 * Finds PICCData and SDMMAC in a secure link by their shape (a run of exactly
 * 32 hex characters, then one of 16), whatever the parameter names or whether
 * they sit in the query or the path. Null when the link has no such pair.
 */
export function linkCodeSpans(url: string): LinkCodeSpans | null {
  const picc = /(?<![0-9A-Fa-f])[0-9A-Fa-f]{32}(?![0-9A-Fa-f])/.exec(url);
  if (!picc) return null;
  const from = picc.index + 32;
  const mac = /(?<![0-9A-Fa-f])[0-9A-Fa-f]{16}(?![0-9A-Fa-f])/.exec(url.slice(from));
  if (!mac) return null;
  return { picc: [picc.index, from], mac: [from + mac.index, from + mac.index + 16] };
}

/**
 * The link as a template: for a secure link, its two codes replaced by
 * {PICC} and {MAC} (the form typed in Set up SDM). Any other link is returned
 * as it is.
 */
export function linkTemplate(url: string, dynamic: boolean): string {
  const s = dynamic ? linkCodeSpans(url) : null;
  if (!s) return url;
  return url.slice(0, s.picc[0]) + '{PICC}' + url.slice(s.picc[1], s.mac[0]) + '{MAC}' + url.slice(s.mac[1]);
}
