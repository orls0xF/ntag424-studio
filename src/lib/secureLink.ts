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

/**
 * The part of a link that stays the same at every tap: for a secure link, the
 * address without the per-tap codes at its end (`?p=…&c=…`, or `&p=…&c=…` when
 * the address has its own query). Any other link is returned as it is.
 */
export function linkBase(url: string, dynamic: boolean): string {
  return dynamic ? url.replace(/[?&]p=[0-9A-Fa-f]*&c=[0-9A-Fa-f]*$/, '') : url;
}
