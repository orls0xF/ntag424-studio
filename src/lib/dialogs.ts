// Native file dialogs via @tauri-apps/plugin-dialog, with a prompt() fallback
// in the browser demo mode.

import { isTauri } from './bridge';

const VAULT_FILTER = [{ name: 'NTAG 424 vault', extensions: ['vault', 'json'] }];

async function dialogs() {
  return import('@tauri-apps/plugin-dialog');
}

/** Asks for an existing vault file. Returns `null` when cancelled. */
export async function pickVaultToOpen(defaultPath?: string | null): Promise<string | null> {
  if (!isTauri) return window.prompt('Demo mode: path of the vault to open', defaultPath ?? '/Users/demo/Documents/ntag424.vault');
  const { open } = await dialogs();
  const r = await open({ title: 'Open key vault', multiple: false, directory: false, filters: VAULT_FILTER, defaultPath: defaultPath ?? undefined });
  return typeof r === 'string' ? r : null;
}

/** Asks where to create a new vault. Returns `null` when cancelled. */
export async function pickVaultToCreate(): Promise<string | null> {
  if (!isTauri) return window.prompt('Demo mode: path of the new vault', '/Users/demo/Documents/new.vault');
  const { save } = await dialogs();
  return save({ title: 'Create key vault', filters: VAULT_FILTER, defaultPath: 'ntag424.vault' });
}

/** Asks where to write a vault backup. Returns `null` when cancelled. */
export async function pickBackupPath(): Promise<string | null> {
  const stamp = new Date().toISOString().slice(0, 10);
  if (!isTauri) return window.prompt('Demo mode: backup destination', `/Users/demo/Documents/ntag424-backup-${stamp}.vault`);
  const { save } = await dialogs();
  return save({ title: 'Back up key vault', filters: VAULT_FILTER, defaultPath: `ntag424-backup-${stamp}.vault` });
}
