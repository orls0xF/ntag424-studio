// Guided tasks: their titles, descriptions and icons, and the way back to the
// chip. They open as dialogs over the chip (openTask, src/chip/modals.ts); the
// task views themselves live in their own files in this folder and are mapped
// to ids in ./views.ts.

import type { Component } from 'vue';
import { KeyRound, Link, Lock, ScanLine, SearchCheck, ShieldCheck } from '@lucide/vue';
import { closeModal, openTask, type TaskId } from '../../state/app';
import { useTagSummary } from '../../state/summary';

export type { TaskId };

/** One guided task. */
export interface TaskDef {
  id: TaskId;
  /** Dialog title. */
  title: string;
  /** One plain line about what it does. */
  description: string;
  icon: Component;
}

/** The six guided tasks. */
export const TASKS: TaskDef[] = [
  {
    id: 'read',
    title: 'Tag summary',
    description: 'Link, rules, keys, originality',
    icon: ScanLine,
  },
  {
    id: 'write-link',
    title: 'Write a simple link',
    description: 'Static NDEF URL',
    icon: Link,
  },
  {
    id: 'secure-link',
    title: 'Set up a secure link',
    description: 'SUN: new code at every tap',
    icon: ShieldCheck,
  },
  {
    id: 'protect-keys',
    title: 'Protect with new keys',
    description: 'Replace all five keys',
    icon: KeyRound,
  },
  {
    id: 'lock-forever',
    title: 'Lock forever',
    description: 'Freeze the link and its rules',
    icon: Lock,
  },
  {
    id: 'check-link',
    title: 'Check a link',
    description: 'Verify a SUN link offline',
    icon: SearchCheck,
  },
];

/** Task definition by id. */
export function taskById(id: TaskId): TaskDef {
  return TASKS.find((t) => t.id === id) ?? TASKS[0];
}

/** Opens a task (fresh state each time). */
export { openTask };

/**
 * Closes the dialog over the chip (a guided task or an expert tool) and shows
 * the chip again. With `refresh: true` the tag is read again (read-only) so the
 * chip shows what the task changed; use it after any write (a write already
 * marks the tag for a re-read, so this is a safety net). Reading a secure link
 * moves its tap counter on by one, like a phone.
 */
export function goHome(opts: { refresh?: boolean } = {}): void {
  closeModal();
  if (opts.refresh) void useTagSummary().refresh();
}

/** Same as {@link goHome}: back to the chip. */
export const backToChip = goHome;
