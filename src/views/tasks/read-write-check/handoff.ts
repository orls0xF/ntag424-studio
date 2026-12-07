// Hands a link from one guided task to "Check a link" (e.g. "Check this link"
// in "Read the tag"). Kept apart from app.verifyUrl, which the expert
// verifier (Secure link builder) consumes.

import { openTask } from '../../../state/app';

let pending: string | null = null;

/** Opens "Check a link" with this link already filled in. */
export function checkThisLink(url: string): void {
  pending = url;
  openTask('check-link');
}

/** Takes the handed-over link, if any (once). */
export function takeLinkToCheck(): string | null {
  const url = pending;
  pending = null;
  return url;
}
