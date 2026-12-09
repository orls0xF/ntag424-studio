// Checks a URI typed for "Write URI" and works out how many bytes it takes on
// the tag. Any URI is accepted (http, tel:, mailto:, custom schemes, IPs,
// localhost); https is only a suggestion. Only an empty value or one that does
// not fit the file is refused.

import { encodeNdefFile } from '../../../lib/ndef';

/** Result of checking a typed URI. */
export interface AddressCheck {
  /** The URI to write (trimmed), or null while it cannot be written. */
  url: string | null;
  /** Why it cannot be written, or null. */
  problem: string | null;
  /** A short non-blocking remark (e.g. no scheme), or null. */
  hint: string | null;
  /** A suggested address the user can accept with one click, or null. */
  fix: string | null;
  /** Bytes the URI takes in the tag's NDEF file (length + record), or null. */
  fileLength: number | null;
}

const HOST = /^[a-z0-9-]+(\.[a-z0-9-]+)+\.?$/i;

/** Checks a typed URI. `capacity` is the size of the tag's NDEF file in bytes (null = unknown). */
export function checkAddress(input: string, capacity: number | null): AddressCheck {
  const text = input.trim();
  const none: AddressCheck = { url: null, problem: null, hint: null, fix: null, fileLength: null };
  if (!text) return none;
  const fileLength = encodeNdefFile([{ kind: 'uri', uri: text }]).length;
  if (capacity !== null && fileLength > capacity) return { ...none, fileLength, problem: `Too long by ${fileLength - capacity} bytes` };
  let hint: string | null = null;
  let fix: string | null = null;
  if (/^http:\/\//i.test(text)) {
    hint = 'http';
    fix = `https://${text.slice(7)}`;
  } else if (!/^[a-z][a-z0-9+.-]*:/i.test(text)) {
    hint = 'No scheme';
    if (HOST.test(text.split(/[/?#]/)[0])) fix = `https://${text}`;
  } else if (/\s/.test(text)) {
    hint = 'Contains spaces';
  }
  return { url: text, problem: null, hint, fix, fileLength };
}
