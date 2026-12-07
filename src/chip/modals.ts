// What opens as a dialog over the chip, by id (openTask(id, props) in
// src/state/app.ts). Three frames:
//   'task'  a guided task (src/views/tasks): it draws its own header (TaskPage)
//   'tool'  an expert tool: the host draws the title and the Close button
//   'self'  a component that is already a dialog (it gets `open` and emits `close`)
//
//   id               component                       props
//   'read'           Read the tag                    –
//   'write-link'     Write a simple link             –
//   'secure-link'    Set up a secure link            –
//   'protect-keys'   Protect with keys (all keys)    –
//   'lock-forever'   Lock forever                    –
//   'check-link'     Check a link                    –
//   'change-key'     Replace one key (wizard)        { initialSlot: 0..4, currentVersions?: (number | null)[] }
//   'file-expert'    File expert tools               { fileNo: 1 | 2 | 3 }   settings, bytes, data editor, rule editor
//   'chip-config'    Chip settings (danger zone)     –                       Random ID, LRP, failed-try limit
//   'sun-builder'    Secure link builder / checker   –
// Every irreversible step keeps its exact confirmation phrase (api.ts CONFIRM), enforced again in Rust.

import type { Component } from 'vue';
import type { ModalId } from '../state/app';
import { TASK_VIEWS } from '../views/tasks/views';
import ChangeKeyWizard from '../views/keys/ChangeKeyWizard.vue';
import FilePanel from '../views/files/FilePanel.vue';
import ConfigView from '../views/ConfigView.vue';
import SunView from '../views/SunView.vue';

/** How one dialog is shown. */
export interface ModalDef {
  component: Component;
  frame: 'task' | 'tool' | 'self';
  /** Title of a 'tool' dialog. */
  title?: (props: Record<string, unknown>) => string;
  /** One plain line under the title of a 'tool' dialog. */
  subtitle?: string;
}

export const MODALS: Record<ModalId, ModalDef> = {
  read: { component: TASK_VIEWS.read, frame: 'task' },
  'write-link': { component: TASK_VIEWS['write-link'], frame: 'task' },
  'secure-link': { component: TASK_VIEWS['secure-link'], frame: 'task' },
  'protect-keys': { component: TASK_VIEWS['protect-keys'], frame: 'task' },
  'lock-forever': { component: TASK_VIEWS['lock-forever'], frame: 'task' },
  'check-link': { component: TASK_VIEWS['check-link'], frame: 'task' },
  'change-key': { component: ChangeKeyWizard, frame: 'self' },
  'file-expert': {
    component: FilePanel,
    frame: 'tool',
    title: (p) => `File ${String(p.fileNo ?? '')} · expert tools`,
    subtitle: 'The raw settings and bytes of this file, with editors for its content and its rules.',
  },
  'chip-config': {
    component: ConfigView,
    frame: 'tool',
    title: () => 'Chip settings',
    subtitle: 'Random ID, LRP mode and the failed-try limit. Each change needs the master key; some can never be undone.',
  },
  'sun-builder': {
    component: SunView,
    frame: 'tool',
    title: () => 'Secure link builder',
    subtitle: 'Build your own secure link layout, or check a link from a tap.',
  },
};
