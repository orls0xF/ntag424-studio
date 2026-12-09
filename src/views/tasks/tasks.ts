// Guided tasks: their titles, descriptions and icons, and the way back to the
// chip. They open as dialogs over the chip (openTask, src/chip/modals.ts); the
// task views themselves live in their own files in this folder and are mapped
// to ids in ./views.ts.

import type { Component } from 'vue';
import { Link, Lock, RefreshCcw, ScanLine, SearchCheck, ShieldCheck } from '@lucide/vue';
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
    description: 'NDEF, access rights, keys, originality',
    icon: ScanLine,
  },
  {
    id: 'write-link',
    title: 'Write URI',
    description: 'Static NDEF URI record',
    icon: Link,
  },
  {
    id: 'secure-link',
    title: 'Set up SDM',
    description: 'NDEF URI with {PICC} and {MAC}',
    icon: ShieldCheck,
  },
  {
    id: 'protect-keys',
    title: 'Replace all keys',
    description: 'Key 0–4, random, saved first',
    icon: RefreshCcw,
  },
  {
    id: 'lock-forever',
    title: 'Lock forever',
    description: 'File 02 · NDEF: W, RW, C never',
    icon: Lock,
  },
  {
    id: 'check-link',
    title: 'Check link',
    description: 'Verify an SDM URI offline',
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
