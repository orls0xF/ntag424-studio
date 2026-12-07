// Plain words for the rules (access rights) of a file, and what a change of
// those rules would mean, for the file inspector. Pure functions, no tag access.
//
//   ruleSentence('read', 0xE)        'Anyone can read this.'
//   ruleSentence('write', 0)         'Key 0 can rewrite this.'
//   ruleSentence('change', 0xF)      'Never: nobody can ever change these rules.'
//   readWhoOf(access) / writeWhoOf(access)   'Anyone', 'Key 2 or Key 3', 'Nobody'
//   planRuleChange(fileNo, before, after, ctx)   the changes in plain words, warnings,
//                                                and the confirmation phrase the tag needs (api.ts CONFIRM)

import type { AccessCond, AccessRights, FileSettings, FileSettingsInput } from '../../lib/types';
import { CONFIRM } from '../../lib/api';
import { FREE, NEVER, settingsToInput } from '../../lib/fileSettings';
import type { KeysState } from '../../state/summary';
import { RIGHTS, RIGHT_LABELS, accessLabel, isKeyNo, keyShort, whoLabel, type KeyNo, type Right } from '../keys';

/** The access conditions a rule can take, in menu order. */
export const RULE_CHOICES: readonly AccessCond[] = [FREE, 0, 1, 2, 3, 4, NEVER];

/** Menu label of an access condition. */
export function choiceLabel(c: AccessCond): string {
  if (c === FREE) return 'Anyone (no key)';
  if (c === NEVER) return 'Never (nobody)';
  if (c === 0) return 'Key 0 · Master key';
  return accessLabel(c);
}

const VERB: Record<Right, string> = {
  read: 'read this',
  write: 'rewrite this',
  readWrite: 'read and rewrite this',
  change: 'change these rules',
};

const NEVER_TEXT: Record<Right, string> = {
  read: 'Never: this rule lets nobody read.',
  write: 'Never: this rule lets nobody rewrite it.',
  readWrite: 'Never: this rule opens nothing.',
  change: 'Never: nobody can ever change these rules.',
};

/**
 * One plain sentence for one rule: "Anyone can read this.", "Key 0 can rewrite this.", …
 * Never "Only": another rule may grant the same (Read & write counts for Read and for Write).
 */
export function ruleSentence(right: Right, c: AccessCond | null): string {
  if (c === null) return 'Not read yet.';
  if (c === FREE) return `Anyone can ${VERB[right]}.`;
  if (c === NEVER) return NEVER_TEXT[right];
  if (isKeyNo(c)) return right === 'readWrite' ? `${keyShort(c)} can read and rewrite this (it counts for Read and for Write).` : `${keyShort(c)} can ${VERB[right]}.`;
  return 'An unknown value: this tag uses a setting the app does not know.';
}

/** Who can read the content (Read or Read & write). */
export function readWhoOf(a: AccessRights): string {
  return whoLabel([a.read, a.readWrite]);
}

/** Who can rewrite the content (Write or Read & write). */
export function writeWhoOf(a: AccessRights): string {
  return whoLabel([a.write, a.readWrite]);
}

function readIsFree(a: AccessRights): boolean {
  return a.read === FREE || a.readWrite === FREE;
}
function writeIsFree(a: AccessRights): boolean {
  return a.write === FREE || a.readWrite === FREE;
}

/** One rule that changes. */
export interface RuleChange {
  right: Right;
  from: AccessCond;
  to: AccessCond;
}

/** A plain note about a rule change. */
export interface RuleNote {
  tone: 'info' | 'warn' | 'danger';
  text: string;
}

/** What applying new rules would do. */
export interface RulePlan {
  changes: RuleChange[];
  /** Reading / rewriting before and after, in plain words, when they change. */
  reading: { from: string; to: string } | null;
  writing: { from: string; to: string } | null;
  notes: RuleNote[];
  /** Exact phrase the tag command needs (CONFIRM.lockForever / CONFIRM.freeChange), or null. */
  phrase: string | null;
  /** The rules can never be changed again afterwards. */
  irreversible: boolean;
  /** Rules and content are frozen for good afterwards. */
  sealed: boolean;
}

/** What the editor knows besides the rules. */
export interface RuleContext {
  /** The secure link is on (file 2). */
  secureLink: boolean;
  /** The key unlocked now, or null. */
  activeKey: KeyNo | null;
  keyStates: readonly KeysState[];
}

/** Works out, in plain words, what changing the rules of `fileNo` from `before` to `after` would do. */
export function planRuleChange(fileNo: number, before: AccessRights, after: AccessRights, ctx: RuleContext): RulePlan {
  const changes: RuleChange[] = RIGHTS.filter((r) => before[r] !== after[r]).map((r) => ({ right: r, from: before[r], to: after[r] }));
  const notes: RuleNote[] = [];
  const rb = readWhoOf(before);
  const ra = readWhoOf(after);
  const wb = writeWhoOf(before);
  const wa = writeWhoOf(after);
  const irreversible = after.change === NEVER;
  const sealed = irreversible && after.write === NEVER && after.readWrite === NEVER;

  if (changes.length) {
    if (irreversible && before.change !== NEVER) {
      notes.push({
        tone: 'danger',
        text: sealed
          ? 'Locked forever: nobody, not even with the master key, can ever change these rules or rewrite this file again.'
          : `Locked forever: nobody, not even with the master key, can ever change these rules again. The content can still be rewritten by ${wa === 'Anyone' ? 'anyone' : wa}.`,
      });
    }
    if (after.change === FREE) {
      notes.push({ tone: 'danger', text: 'Anyone with a phone could change these rules without a key, or even lock this file forever.' });
    } else if (isKeyNo(after.change) && after.change !== before.change) {
      const k = after.change;
      if (ctx.activeKey !== k) notes.push({ tone: 'warn', text: `After this, only ${keyShort(k)} can change these rules. Make sure you have ${keyShort(k)}.` });
    }
    if (isKeyNo(after.change) && ctx.keyStates[after.change] === 'factory') {
      notes.push({ tone: 'warn', text: `${keyShort(after.change)} is still the factory key, so anyone could use it to change these rules.` });
    }
    if (readIsFree(before) && !readIsFree(after)) {
      if (fileNo === 1) notes.push({ tone: 'danger', text: 'Phones will no longer find the link: they read this card info first, without a key.' });
      if (fileNo === 2) notes.push({ tone: 'danger', text: 'Phones will no longer be able to open the link: they read it without a key.' });
    }
    if (!writeIsFree(before) && writeIsFree(after)) {
      notes.push({ tone: 'warn', text: fileNo === 2 ? 'Anyone with a phone could rewrite your link.' : 'Anyone with a phone could rewrite this file.' });
    }
    if (ra === 'Nobody' && rb !== 'Nobody') {
      notes.push({ tone: 'warn', text: irreversible ? 'Nobody will ever be able to read this file again.' : 'Nobody will be able to read this file while these rules stay.' });
    }
    if (ctx.secureLink && fileNo === 2) {
      notes.push({ tone: 'info', text: 'The secure link stays on. Saving the rules may restart the tap counter at 0.' });
    }
  }

  return {
    changes,
    reading: rb !== ra ? { from: rb, to: ra } : null,
    writing: wb !== wa ? { from: wb, to: wa } : null,
    notes,
    phrase: after.change === NEVER ? CONFIRM.lockForever : after.change === FREE ? CONFIRM.freeChange : null,
    irreversible,
    sealed,
  };
}

/** The settings to send: the file's current settings with new rules (link and secure-link layout kept as they are). */
export function withRules(fs: FileSettings, access: AccessRights): FileSettingsInput {
  const input = settingsToInput(fs);
  return { ...input, access: { ...access } };
}

/** "Read: Key 2 → Anyone" */
export function changeLine(c: RuleChange): string {
  return `${RIGHT_LABELS[c.right].short}: ${accessLabel(c.from)} → ${accessLabel(c.to)}`;
}
