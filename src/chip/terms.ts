// The "?" terms used on the chip drawing. The definitions live in one place,
// src/lib/glossary.ts (also used by the inspector and the wizards); this file
// only gives them the short keys the regions use.

import { GLOSSARY, type GlossaryEntry } from '../lib/glossary';

/** A term that gets a "?" on the chip drawing. */
export type Term = GlossaryEntry;

export const TERMS = {
  cc: GLOSSARY.CC,
  ndef: GLOSSARY.NDEF,
  sdm: GLOSSARY.SDM,
  lrp: GLOSSARY.LRP,
  randomId: GLOSSARY['random UID'],
  signature: GLOSSARY.originality,
  tagTamper: GLOSSARY['tag tamper'],
} as const satisfies Record<string, Term>;

/** Technical names of the files: 'File 01 · CC'. */
export const FILE_TECH: Record<1 | 2 | 3, { short: string; term: keyof typeof TERMS | null }> = {
  1: { short: 'CC', term: 'cc' },
  2: { short: 'NDEF', term: 'ndef' },
  3: { short: 'Data', term: null },
};
