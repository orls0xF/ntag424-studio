// Short definitions of the technical terms shown on the chip drawing, for the
// "?" buttons (Explain with title + text). One line each, at most ~10 words.

/** A term that gets a "?" on the chip drawing. */
export interface Term {
  title: string;
  text: string;
}

export const TERMS = {
  cc: { title: 'CC', text: 'Capability Container: tells readers where the NDEF file is.' },
  ndef: { title: 'NDEF', text: 'NFC Data Exchange Format, the message any reader gets.' },
  sdm: { title: 'SDM', text: 'Secure Dynamic Messaging: new encrypted code and CMAC per read.' },
  lrp: { title: 'LRP', text: 'Leakage Resilient Primitive crypto mode. Irreversible.' },
  randomId: { title: 'Random ID', text: 'A random UID on every activation. Irreversible.' },
  signature: { title: 'Originality signature', text: 'NXP ECC signature over the UID: proves a genuine chip.' },
} as const satisfies Record<string, Term>;

/** Technical names of the files: 'File 01 · CC'. */
export const FILE_TECH: Record<1 | 2 | 3, { short: string; term: keyof typeof TERMS | null }> = {
  1: { short: 'CC', term: 'cc' },
  2: { short: 'NDEF', term: 'ndef' },
  3: { short: 'Data', term: null },
};
