// Glossary used by the Explain component ("?" next to a word). Only real
// technical terms, one short definition each (max ~10 words).
// Add a term here, then use <Explain term="…" />.

/** One glossary entry. */
export interface GlossaryEntry {
  /** Display name of the term, as it appears in the popover title. */
  title: string;
  /** One short definition. */
  text: string;
}

/** All glossary terms. Keys are the `term` values accepted by Explain. */
export const GLOSSARY = {
  CC: {
    title: 'CC (Capability Container)',
    text: 'Tells readers where the NDEF file is.',
  },
  NDEF: {
    title: 'NDEF',
    text: 'Standard NFC data format, e.g. a URL.',
  },
  SDM: {
    title: 'SDM (Secure Dynamic Messaging)',
    text: 'Tag writes a fresh encrypted code and CMAC per read.',
  },
  LRP: {
    title: 'LRP',
    text: 'Leakage Resilient Primitive: alternative crypto mode. Irreversible.',
  },
  'random UID': {
    title: 'Random ID',
    text: 'A different UID at every select. Irreversible.',
  },
  originality: {
    title: 'Originality signature',
    text: 'NXP ECC signature over the UID.',
  },
  // Kept for the chip drawing; the panels use the terms above.
  'secure link': {
    title: 'SDM (Secure Dynamic Messaging)',
    text: 'Tag writes a fresh encrypted code and CMAC per read.',
  },
  'tap counter': {
    title: 'SDM read counter',
    text: '+1 at every NDEF read.',
  },
  'master key': {
    title: 'Key 0',
    text: 'Changes keys, file settings and configuration.',
  },
  'factory keys': {
    title: 'Factory key',
    text: 'All zeros. Public.',
  },
  vault: {
    title: 'Your keys',
    text: 'Password-encrypted key file on this computer.',
  },
} as const satisfies Record<string, GlossaryEntry>;

/** A term that has a glossary entry. */
export type GlossaryTerm = keyof typeof GLOSSARY;
