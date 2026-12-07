// Guided tasks opened from Home: their titles, descriptions and icons (the
// Home cards), the hint shown on a card when the task does not make sense yet,
// and the way back to Home. The task views themselves live in their own files
// in this folder and are mapped to ids in ./views.ts.

import type { Component } from 'vue';
import { KeyRound, Link, Lock, ScanLine, SearchCheck, ShieldCheck } from '@lucide/vue';
import { goTo, openTask, type TaskId } from '../../state/app';
import { useTagSummary, type TagSummary } from '../../state/summary';

export type { TaskId };

/** One guided task. */
export interface TaskDef {
  id: TaskId;
  /** Card and page title. */
  title: string;
  /** One line under the title on the Home card. */
  description: string;
  icon: Component;
}

/** The six tasks, in Home order. */
export const TASKS: TaskDef[] = [
  {
    id: 'read',
    title: 'Read the tag',
    description: 'See what is on the tag and what a phone will open.',
    icon: ScanLine,
  },
  {
    id: 'write-link',
    title: 'Write a simple link',
    description: 'Put a web address on the tag. A phone opens it with a tap.',
    icon: Link,
  },
  {
    id: 'secure-link',
    title: 'Set up a secure link',
    description: 'A link that changes at every tap, so copies can be spotted.',
    icon: ShieldCheck,
  },
  {
    id: 'protect-keys',
    title: 'Protect with keys',
    description: 'Replace the factory keys with your own and keep them safe.',
    icon: KeyRound,
  },
  {
    id: 'lock-forever',
    title: 'Lock forever',
    description: 'Freeze the tag so nobody can change it again.',
    icon: Lock,
  },
  {
    id: 'check-link',
    title: 'Check a link',
    description: 'Paste a link from a tap and see if it is real and fresh.',
    icon: SearchCheck,
  },
];

/** Task definition by id. */
export function taskById(id: TaskId): TaskDef {
  return TASKS.find((t) => t.id === id) ?? TASKS[0];
}

/** A short hint shown on a Home card. `tone` picks the colour. */
export interface TaskHint {
  text: string;
  tone: 'warn' | 'info' | 'ok';
}

/**
 * Hint for a task card given the current tag summary, or null. Cards are never
 * hidden (and stay clickable): the hint only says what to do first or what to expect.
 */
export function taskHint(id: TaskId, s: Readonly<TagSummary>): TaskHint | null {
  // Without a tag, Home already says "Place a tag on the reader" above the cards.
  if (id === 'check-link') return s.present ? null : { text: 'Works without a tag', tone: 'info' };
  if (!s.present) return null;
  switch (id) {
    case 'write-link':
      if (s.writeProtection === 'locked') return { text: 'This tag is locked forever', tone: 'warn' };
      if (s.writeProtection === 'key') return { text: 'Needs your key', tone: 'info' };
      if (s.link.dynamic) return { text: 'Replaces the secure link', tone: 'warn' };
      return null;
    case 'secure-link':
      if (s.writeProtection === 'locked') return { text: 'This tag is locked forever', tone: 'warn' };
      if (s.keys === 'factory') return { text: 'Protect the keys first', tone: 'warn' };
      // With keys not checked yet, the secure link may still be forgeable: say nothing rather than "done".
      if (s.link.dynamic && s.keys === 'custom') return { text: 'Already set up', tone: 'ok' };
      return null;
    case 'protect-keys':
      if (s.keys === 'factory') return { text: 'Recommended', tone: 'warn' };
      if (s.keys === 'custom') return { text: 'Already protected', tone: 'ok' };
      return null;
    case 'lock-forever':
      if (s.writeProtection === 'locked') return { text: 'Already locked', tone: 'ok' };
      if (s.keys === 'factory') return { text: 'Protect the keys first', tone: 'warn' };
      return null;
    default:
      return null;
  }
}

/** Opens a task (fresh state each time). */
export { openTask };

/**
 * Leaves the current task and shows Home. With `refresh: true` the tag summary
 * is read again (read-only) so Home shows what the task changed; use it after
 * any write. Reading a secure link moves its tap counter on by one, like a phone.
 */
export function goHome(opts: { refresh?: boolean } = {}): void {
  goTo('home');
  if (opts.refresh) void useTagSummary().refresh();
}
