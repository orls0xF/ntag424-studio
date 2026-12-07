// APDU log buffer fed by the `apdu-log` event, capped at 1000 entries.

import { shallowRef, triggerRef } from 'vue';
import type { ApduLogEntry } from '../lib/types';

/** Maximum number of entries kept in memory. */
export const LOG_CAP = 1000;

/** Log entries, oldest first. Mutated in place; use {@link triggerRef} semantics. */
export const apduLog = shallowRef<ApduLogEntry[]>([]);

let pending = false;

/** Appends an entry, dropping the oldest beyond {@link LOG_CAP}. Updates are batched per frame. */
export function pushApdu(e: ApduLogEntry): void {
  const arr = apduLog.value;
  arr.push(e);
  if (arr.length > LOG_CAP) arr.splice(0, arr.length - LOG_CAP);
  if (!pending) {
    pending = true;
    requestAnimationFrame(() => {
      pending = false;
      triggerRef(apduLog);
    });
  }
}

/** Clears the log. */
export function clearApduLog(): void {
  apduLog.value = [];
}
