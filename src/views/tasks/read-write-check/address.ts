// Checks a web address typed for "Write a simple link" and works out how many
// bytes it takes on the tag.

import { encodeNdefFile } from '../../../lib/ndef';

/** Result of checking a typed web address. */
export interface AddressCheck {
  /** The address to write (trimmed), or null while it is not acceptable. */
  url: string | null;
  /** Plain explanation of what is wrong, or null. */
  problem: string | null;
  /** A corrected address the user can accept with one click, or null. */
  fix: string | null;
  /** Host shown in the preview ("example.com"). */
  host: string | null;
  /** Bytes the link takes in the tag's link file (length + record), or null. */
  fileLength: number | null;
}

const HOST = /^[a-z0-9-]+(\.[a-z0-9-]+)+\.?$/i;

/** Checks a typed address. `capacity` is the size of the tag's link file in bytes (null = unknown). */
export function checkAddress(input: string, capacity: number | null): AddressCheck {
  const text = input.trim();
  const none: AddressCheck = { url: null, problem: null, fix: null, host: null, fileLength: null };
  if (!text) return none;
  if (/\s/.test(text)) return { ...none, problem: 'A web address cannot contain spaces.' };
  if (/^http:\/\//i.test(text)) {
    return { ...none, problem: 'Use a secure address that starts with https://. Phones may warn about http:// links.', fix: `https://${text.slice(7)}` };
  }
  if (!/^https:\/\//i.test(text)) {
    const looksLikeHost = HOST.test(text.split(/[/?#]/)[0]) && !/^[a-z][a-z0-9+.-]*:/i.test(text);
    return {
      ...none,
      problem: 'The address must start with https://',
      fix: looksLikeHost ? `https://${text}` : null,
    };
  }
  let parsed: URL;
  try {
    parsed = new URL(text);
  } catch {
    return { ...none, problem: 'This does not look like a web address. Check it and try again.' };
  }
  if (!HOST.test(parsed.hostname)) return { ...none, problem: 'This does not look like a web address: the part after https:// should be a site name such as example.com.' };
  const fileLength = encodeNdefFile([{ kind: 'uri', uri: text }]).length;
  if (capacity !== null && fileLength > capacity) {
    return { ...none, host: parsed.hostname, fileLength, problem: `This address is too long for the tag. Make it ${fileLength - capacity} characters shorter.` };
  }
  return { url: text, problem: null, fix: null, host: parsed.hostname, fileLength };
}
