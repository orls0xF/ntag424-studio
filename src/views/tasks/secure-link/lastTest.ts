// The last successful test of a secure link, per tag serial number, kept for a
// few minutes in memory: so "Lock forever" does not say "Not tested yet" right
// after the secure link was tested in "Set up a secure link".

const KEEP_MS = 10 * 60 * 1000;
const tests = new Map<string, number>();

/** Remembers that the secure link of `uid` was just tested and works. */
export function rememberTest(uid: string | null): void {
  if (uid) tests.set(uid, Date.now());
}

/** True when the secure link of `uid` was tested and worked in the last few minutes. */
export function testedRecently(uid: string | null): boolean {
  const at = uid ? tests.get(uid) : undefined;
  return at !== undefined && Date.now() - at < KEEP_MS;
}
