// Guarded localStorage access: storage may be unavailable (private mode,
// blocked site data), so every access is wrapped and failures are ignored.

const PREFIX = 'ntag424studio.';

/** The localStorage key of a preference (to match `storage` events from another window). */
export function prefKey(key: string): string {
  return PREFIX + key;
}

/** Reads a stored string, or `null` when missing or unavailable. */
export function loadPref(key: string): string | null {
  try {
    return window.localStorage.getItem(PREFIX + key);
  } catch {
    return null;
  }
}

/** Stores a string; silently does nothing when storage is unavailable. */
export function savePref(key: string, value: string): void {
  try {
    window.localStorage.setItem(PREFIX + key, value);
  } catch {
    /* storage unavailable: preference is not persisted */
  }
}
