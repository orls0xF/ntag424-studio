// Task id -> task view. Each task lives in its own file, so it can be replaced
// without touching this map or the chip screen.

import type { Component } from 'vue';
import type { TaskId } from '../../state/app';
import ReadTagTask from './ReadTagTask.vue';
import WriteLinkTask from './WriteLinkTask.vue';
import SecureLinkTask from './SecureLinkTask.vue';
import ProtectKeysTask from './ProtectKeysTask.vue';
import LockForeverTask from './LockForeverTask.vue';
import CheckLinkTask from './CheckLinkTask.vue';

/** The view of each guided task. */
export const TASK_VIEWS: Record<TaskId, Component> = {
  read: ReadTagTask,
  'write-link': WriteLinkTask,
  'secure-link': SecureLinkTask,
  'protect-keys': ProtectKeysTask,
  'lock-forever': LockForeverTask,
  'check-link': CheckLinkTask,
};
