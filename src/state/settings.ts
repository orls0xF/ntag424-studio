// UI preferences (Settings drawer). Stored with loadPref/savePref as one JSON
// blob; missing or invalid fields fall back to the defaults below.

import { computed, reactive, watch } from 'vue';
import type { AccessCond, CommMode } from '../lib/types';
import { loadPref, prefKey, savePref } from './storage';

/** Defaults the "Set up SDM" task starts from. */
export interface SdmDefaults {
  /** URL template with {PICC}, {MAC} (and other) placeholders. */
  url: string;
  piccKey: AccessCond;
  macKey: AccessCond;
  ctrRetKey: AccessCond;
  read: AccessCond;
  write: AccessCond;
  readWrite: AccessCond;
  change: AccessCond;
  commMode: CommMode;
}

export interface Settings {
  /** Key values visible without pressing Reveal (KeyInspector). */
  showKeyValues: boolean;
  /** Seconds before a revealed saved key is hidden again; 0 = never. */
  revealSeconds: number;
  /** Prove a new key by unlocking with it after ChangeKey. */
  verifyKeyChange: boolean;
  sdm: SdmDefaults;
  /** Read the NDEF file without closing the session (static SDM template). */
  readInSession: boolean;
  /** "Your keys" idle auto-lock, minutes; 0 = never. */
  autoLockMinutes: number;
  /** When a tag is placed, try key 0 with the factory key once (see state/autoUnlock.ts). */
  autoUnlockFactory: boolean;
}

export const DEFAULT_SETTINGS: Settings = {
  showKeyValues: true,
  revealSeconds: 20,
  verifyKeyChange: true,
  sdm: {
    url: '',
    piccKey: 1,
    macKey: 2,
    ctrRetKey: 1,
    read: 0xe,
    write: 0,
    readWrite: 0,
    change: 0,
    commMode: 'plain',
  },
  readInSession: false,
  autoLockMinutes: 15,
  autoUnlockFactory: true,
};

const KEY = 'settings';

function load(): Settings {
  const d = structuredClone(DEFAULT_SETTINGS);
  try {
    const raw = JSON.parse(loadPref(KEY) ?? '{}') as Partial<Settings>;
    for (const k of Object.keys(d) as (keyof Settings)[]) {
      const v = raw[k];
      if (k === 'sdm') {
        if (v && typeof v === 'object') {
          for (const s of Object.keys(d.sdm) as (keyof SdmDefaults)[]) {
            const sv = (v as Partial<SdmDefaults>)[s];
            if (typeof sv === typeof d.sdm[s]) (d.sdm as unknown as Record<string, unknown>)[s] = sv;
          }
        }
      } else if (typeof v === typeof d[k]) {
        (d as unknown as Record<string, unknown>)[k] = v;
      }
    }
  } catch {
    /* corrupt blob: defaults */
  }
  return d;
}

/** Current settings (reactive, persisted on change). */
export const settings = reactive<Settings>(load());
watch(settings, (s) => savePref(KEY, JSON.stringify(s)), { deep: true });

// Settings live in their own window: follow the changes it saves.
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === prefKey(KEY)) Object.assign(settings, load());
  });
}

/** True when every setting has its default value (nothing to reset). */
export const settingsAreDefault = computed(() => JSON.stringify(settings) === JSON.stringify(DEFAULT_SETTINGS));

/** Restores every default. */
export function resetSettings(): void {
  Object.assign(settings, structuredClone(DEFAULT_SETTINGS));
}

/** Whether `key_change` proves the new key by unlocking with it. */
export const verifyKeyChange = computed(() => settings.verifyKeyChange);
/** Defaults for the "Set up SDM" task. */
export const sdmDefaults = computed<SdmDefaults>(() => settings.sdm);
