// Plain-language wording for backend errors, for the simple (non-expert) UI.
// The technical message stays available in the expert tools, the command log and the toasts.

import type { AppError } from './types';
import { isCardGone, toAppError } from './errors';

/**
 * Turns any error thrown by a command into one or two short sentences a
 * non-expert can act on. Accepts an {@link AppError} or anything `call()` throws.
 */
export function plainError(e: unknown): string {
  const err: AppError = toAppError(e);
  if (isCardGone(err)) return 'The tag moved away from the reader. Put it back on the reader and try again.';
  switch (err.sw) {
    case 0x91ae:
      return 'The tag refused the key: it is not the right one.';
    case 0x91ad:
      return 'The tag is pausing after too many wrong keys. Wait a little and try again.';
    case 0x919d:
      return 'The tag refused: this needs a key, or the tag is locked.';
    case 0x91ee:
    case 0x910e:
      return 'The tag could not save the change. Keep it still on the reader and try again.';
    case 0x911e:
      return 'The tag rejected the data because a key did not match.';
    default:
      break;
  }
  switch (err.code) {
    case 'reader':
      return /not connected|no reader/i.test(err.message)
        ? 'No reader is connected. Plug in the reader and try again.'
        : 'The reader did not respond. Check the cable, put the tag back and try again.';
    case 'vault':
      if (/wrong password/i.test(err.message)) return 'That password is not right. Try again.';
      return /locked/i.test(err.message)
        ? 'Your keys are locked. Unlock them in “Your keys” and try again.'
        : `There is a problem with your keys file: ${err.message}`;
    case 'input':
    case 'confirmation_required':
      return err.message;
    case 'card':
    case 'protocol':
      return `The tag refused the operation (${err.message}).`;
    default:
      return `Something went wrong: ${err.message}`;
  }
}
