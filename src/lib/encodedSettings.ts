// The ChangeFileSettings bytes for a settings input, computed by the Rust
// encoder that sends them (`file_settings_encode`): what the UI shows before a
// change is exactly what goes to the tag. Recomputed when the input changes.

import { ref, watch, type Ref } from 'vue';
import * as api from './api';
import type { FileSettings, FileSettingsInput } from './types';
import { plainError } from './plainErrors';

export interface Encoded {
  /** Uppercase hex of the command data, or null (no input, or invalid). */
  hex: string | null;
  /** Why the input cannot be encoded, or null. */
  error: string | null;
}

/** Reactive encoding of `input()`; stale answers are dropped. */
export function useEncodedSettings(input: () => FileSettingsInput | null): Ref<Encoded> {
  const out = ref<Encoded>({ hex: null, error: null });
  let seq = 0;
  watch(
    () => JSON.stringify(input()),
    async () => {
      const my = ++seq;
      const v = input();
      if (!v) {
        out.value = { hex: null, error: null };
        return;
      }
      try {
        const hex = await api.fileSettingsEncode(v);
        if (my === seq) out.value = { hex, error: null };
      } catch (e) {
        if (my === seq) out.value = { hex: null, error: plainError(e) };
      }
    },
    { immediate: true },
  );
  return out;
}

/**
 * The settings bytes the tag reports, in ChangeFileSettings form: the
 * GetFileSettings response without FileType (byte 0) and FileSize (bytes 4–6).
 */
export function tagSettingsHex(fs: Pick<FileSettings, 'raw'>): string {
  const raw = fs.raw.toUpperCase();
  return raw.slice(2, 8) + raw.slice(14);
}
