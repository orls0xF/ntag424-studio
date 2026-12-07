// Plain-language glossary used by the Explain component ("?" next to a word).
// One short sentence per term, written for someone who does not know how the
// NTAG 424 DNA works. Add a term here, then use <Explain term="…" />.

/** One glossary entry. */
export interface GlossaryEntry {
  /** Display name of the term, as it appears in the popover title. */
  title: string;
  /** One-sentence plain explanation. */
  text: string;
}

/** All glossary terms. Keys are the `term` values accepted by Explain. */
export const GLOSSARY = {
  'master key': {
    title: 'Master key',
    text: 'The most important of the tag’s keys: whoever knows it can change the other keys and the tag’s settings.',
  },
  keys: {
    title: 'Keys',
    text: 'Secret codes stored inside the tag; the tag accepts protected changes only from someone who knows the right one.',
  },
  'factory keys': {
    title: 'Factory keys',
    text: 'The keys every new tag ships with, the same on every tag, so anyone could use them to take control of it.',
  },
  'secure link': {
    title: 'Secure link',
    text: 'A link that the tag rewrites with a one-time code at every tap, so a website can tell a real tap from a copied link.',
  },
  'tap counter': {
    title: 'Tap counter',
    text: 'A number inside the tag that goes up by one each time the link is read, so an old link that is reused can be spotted.',
  },
  'link settings': {
    title: 'Link settings',
    text: 'Who can read and rewrite the link, and how the secure link is built; they are stored on the tag next to the link.',
  },
  'lock forever': {
    title: 'Lock forever',
    text: 'Freezes the tag’s settings for good: nobody, not even you, can change them again.',
  },
  vault: {
    title: 'Your keys file',
    text: 'An encrypted file on this computer where the app keeps the keys of your tags, protected by your password.',
  },
  UID: {
    title: 'UID (serial number)',
    text: 'The tag’s serial number, written at the factory and different on every chip.',
  },
  'random UID': {
    title: 'Random UID',
    text: 'A privacy option where the tag shows a different serial number at every tap; once on, it can never be turned off.',
  },
  'genuine NXP chip': {
    title: 'Genuine NXP chip',
    text: 'Every real chip carries a digital signature from NXP, its maker; checking it shows the chip is not a copy.',
  },
  'wrong try': {
    title: 'Wrong try',
    text: 'The tag counts the keys it refuses, but with its usual settings it takes hundreds of wrong tries before anything is blocked, so a few checks do no harm; just do not repeat them over and over.',
  },
  session: {
    title: 'Session',
    text: 'A short secure connection opened with one of the tag’s keys; it ends when the tag leaves the reader.',
  },
} as const satisfies Record<string, GlossaryEntry>;

/** A term that has a glossary entry. */
export type GlossaryTerm = keyof typeof GLOSSARY;
