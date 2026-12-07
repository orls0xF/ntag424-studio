// invoke/listen adapter. Inside Tauri it forwards to @tauri-apps/api; in a plain
// browser (pnpm dev without Tauri) it routes the same calls to the in-memory
// demo mock in ./mock.ts, which is loaded lazily so it never ships in the
// Tauri code path.

import { invoke as tauriInvoke } from '@tauri-apps/api/core';
import { listen as tauriListen, type Event, type EventCallback, type UnlistenFn } from '@tauri-apps/api/event';

export type { UnlistenFn };

/** True when the page runs inside a Tauri webview. */
export const isTauri: boolean = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** True when commands go to the in-memory demo mock. */
export const isDemo: boolean = !isTauri;

let mockModule: Promise<typeof import('./mock')> | null = null;

/** Lazily loads the demo mock (browser only). */
export function loadMock(): Promise<typeof import('./mock')> {
  mockModule ??= import('./mock');
  return mockModule;
}

/** Calls a backend command (Tauri) or its demo equivalent (browser). */
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) return tauriInvoke<T>(cmd, args);
  const mock = await loadMock();
  return mock.mockInvoke<T>(cmd, args ?? {});
}

/** Subscribes to a backend event (Tauri) or its demo equivalent (browser). */
export async function listen<T>(event: string, handler: EventCallback<T>): Promise<UnlistenFn> {
  if (isTauri) return tauriListen<T>(event, handler);
  const mock = await loadMock();
  let id = 0;
  return mock.mockListen<T>(event, (payload: T) => {
    const e: Event<T> = { event, id: ++id, payload };
    handler(e);
  });
}
