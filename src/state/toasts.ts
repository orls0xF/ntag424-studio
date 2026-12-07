// Toast notifications.

import { reactive } from 'vue';
import type { AppError } from '../lib/types';
import { errorTitle } from '../lib/errors';

/** Visual tone of a toast. */
export type ToastKind = 'ok' | 'info' | 'warn' | 'error';

/** One toast notification. */
export interface Toast {
  id: number;
  kind: ToastKind;
  title: string;
  message: string;
  sw: number | null;
}

/** Visible toasts, newest last. */
export const toasts = reactive<Toast[]>([]);
let nextId = 1;
const MAX = 5;

/** Removes a toast by id. */
export function dismissToast(id: number): void {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

/** Shows a toast; errors stay longer than other kinds. */
export function toast(kind: ToastKind, title: string, message = '', sw: number | null = null): void {
  const id = nextId++;
  toasts.push({ id, kind, title, message, sw });
  while (toasts.length > MAX) toasts.shift();
  setTimeout(() => dismissToast(id), kind === 'error' ? 9000 : kind === 'warn' ? 6000 : 3500);
}

/** Shows an error toast for an {@link AppError}. */
export function toastError(err: AppError, context?: string): void {
  toast('error', context ? `${context}: ${errorTitle(err.code).toLowerCase()}` : errorTitle(err.code), err.message, err.sw);
}
