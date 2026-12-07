// "Is my tag safe?": the things on the tag on the reader that anyone could
// abuse, in plain words, with the guided task that fixes each one. Read-only:
// it only looks at what the chip screen already read (rules and key checks).
//
//   safetyIssues.value   [{ id, text, fix: { label, task } | null, part }]  (empty when nothing to fix or not known)
//   writeIsOpen(fileNo, right, cond)   true for a badge that lets anyone rewrite the link or change rules

import { computed } from 'vue';
import type { AccessCond } from '../lib/types';
import { FREE } from '../lib/fileSettings';
import type { ModalId } from '../state/app';
import { FILE_NUMBERS } from '../state/summary';
import { FILE_META, keyStates, present, summary, type ChipPart } from './chipState';
import type { Right } from './keys';

/** One thing to fix on the tag. */
export interface SafetyIssue {
  id: string;
  /** One plain sentence. */
  text: string;
  /** The guided task that fixes it, when there is one. */
  fix: { label: string; task: ModalId } | null;
  /** The part of the chip it is about (selected when the issue is clicked). */
  part: ChipPart;
}

/** True when this permission lets anyone rewrite the link (file 2) or change a file's rules. */
export function writeIsOpen(fileNo: number, right: Right, cond: AccessCond | null): boolean {
  if (cond !== FREE) return false;
  if (right === 'change') return true;
  return fileNo === 2 && (right === 'write' || right === 'readWrite');
}

export const safetyIssues = computed<SafetyIssue[]>(() => {
  if (!present.value) return [];
  const out: SafetyIssue[] = [];
  const link = summary.files[2].settings;
  if (link && (link.access.write === FREE || link.access.readWrite === FREE)) {
    out.push({
      id: 'link-open',
      text: 'Anyone can rewrite your link: any phone with an NFC app could replace it.',
      fix: { label: 'Set up a secure link', task: 'secure-link' },
      part: 'file:2',
    });
  }
  for (const n of FILE_NUMBERS) {
    const fs = summary.files[n].settings;
    if (fs?.access.change === FREE) {
      out.push({
        id: `rules-open-${n}`,
        text: `Anyone can change the rules of ${FILE_META[n].title}, or even lock it forever.`,
        fix: null,
        part: `file:${n}`,
      });
    }
  }
  if (keyStates.value[0] === 'factory') {
    out.push({
      id: 'factory-keys',
      text: 'The tag still has its factory master key: anyone with a reader could change it.',
      fix: { label: 'Protect with new keys', task: 'protect-keys' },
      part: 'key:0',
    });
  }
  return out;
});

/** The master key was never checked on this tag, so it may still be the factory key. */
export const keysUnchecked = computed(() => present.value && keyStates.value[0] === 'unknown');
