// Glossary used by the Explain component ("?" next to a word). Only terms that
// are genuinely unclear; one short line each (max ~12 words).
// Add a term here, then use <Explain term="…" />.

/** One glossary entry. */
export interface GlossaryEntry {
  /** Display name of the term, as it appears in the popover title. */
  title: string;
  /** One short line. */
  text: string;
}

/** All glossary terms. Keys are the `term` values accepted by Explain. */
export const GLOSSARY = {
  'master key': {
    title: 'Master key (Key 0)',
    text: 'Changes keys, file rules and chip settings.',
  },
  'factory keys': {
    title: 'Factory key',
    text: 'All zeros. Public.',
  },
  'secure link': {
    title: 'Secure link (SUN)',
    text: 'Adds a fresh encrypted code and signature at every tap.',
  },
  'tap counter': {
    title: 'Tap counter',
    text: '+1 every time the link is read. Spots replayed links.',
  },
  'random UID': {
    title: 'Random ID',
    text: 'A different serial number at every tap. Irreversible.',
  },
  vault: {
    title: 'Your keys',
    text: 'Password-encrypted file on this computer holding your tag keys.',
  },
} as const satisfies Record<string, GlossaryEntry>;

/** A term that has a glossary entry. */
export type GlossaryTerm = keyof typeof GLOSSARY;
