// Normalisation of rejected command promises into the AppError shape.

import type { AppError } from './types';

const CODES: AppError['code'][] = ['card', 'protocol', 'reader', 'vault', 'input', 'confirmation_required', 'io'];

/** Converts anything thrown by a command or by UI code into an {@link AppError}. */
export function toAppError(e: unknown): AppError {
  if (e && typeof e === 'object' && 'message' in e) {
    const o = e as { code?: unknown; message?: unknown; sw?: unknown };
    const code = CODES.includes(o.code as AppError['code']) ? (o.code as AppError['code']) : 'io';
    return {
      code,
      message: String(o.message ?? 'Unknown error'),
      sw: typeof o.sw === 'number' ? o.sw : null,
    };
  }
  if (typeof e === 'string') return { code: 'io', message: e, sw: null };
  return { code: 'io', message: 'Unknown error', sw: null };
}

/** Title for an error toast by error code. */
export function errorTitle(code: AppError['code']): string {
  switch (code) {
    case 'card':
      return 'Card error';
    case 'protocol':
      return 'Protocol error';
    case 'reader':
      return 'Reader error';
    case 'vault':
      return 'Vault error';
    case 'input':
      return 'Invalid input';
    case 'confirmation_required':
      return 'Confirmation required';
    default:
      return 'Error';
  }
}

/** True when the error is likely due to the card having left the field. */
export function isCardGone(err: AppError): boolean {
  return err.code === 'reader' && /remov|no card|not present|absent/i.test(err.message);
}
