// Plain-language wording for backend errors, for the simple (non-expert) UI.
// The technical message stays available in the expert tools, the command log and the toasts.

import type { AppError } from './types';
import { isCardGone, toAppError } from './errors';

/**
 * Turns any error thrown by a command into a short, specific message.
 * Accepts an {@link AppError} or anything `call()` throws.
 */
export function plainError(e: unknown): string {
  const err: AppError = toAppError(e);
  if (isCardGone(err)) return 'Tag removed';
  switch (err.sw) {
    case 0x91ae:
      return 'Wrong key';
    case 0x91ad:
      return 'Too many wrong keys. Wait, then retry.';
    case 0x919d:
      return 'Permission denied';
    case 0x91ee:
    case 0x910e:
      return 'Write failed (tag moved?). Retry.';
    case 0x911e:
      return 'Integrity error (key mismatch)';
    default:
      break;
  }
  switch (err.code) {
    case 'reader':
      return /not connected|no reader/i.test(err.message)
        ? 'No reader connected'
        : 'Reader not responding';
    case 'vault':
      if (/wrong/i.test(err.message) && /password/i.test(err.message)) return 'Wrong password';
      return /locked/i.test(err.message)
        ? 'Your keys are locked'
        : `Keys file error: ${err.message}`;
    case 'input':
    case 'confirmation_required':
      return err.message;
    case 'card':
    case 'protocol':
      return `Tag refused: ${err.message}`;
    default:
      return `Error: ${err.message}`;
  }
}

/** {@link plainError} followed by one more short sentence, e.g. "Tag removed. Nothing changed." */
export function plainErrorWith(e: unknown, tail: string): string {
  return `${plainError(e).replace(/\.$/, '')}. ${tail}`;
}
