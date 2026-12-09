<script setup lang="ts">
// Inline editor "Replace Key N" in the key inspector: type or generate the new
// value and send ChangeKey right away (Key 0 must be unlocked). The new value
// stays visible in the inspector afterwards (state/knownKeys.ts).
//
// Backup: with "Your keys" unlocked the new key is saved there first (Rust,
// save-first). Without it the key is only on screen: Key 1–4 go through as they
// are; Key 0 asks to type NO BACKUP, because a lost Key 0 freezes the tag.
//
// Props
//   keyNo: 0..4
// Events
//   done     the tag accepted the new key
//   cancel
import { computed, ref, useId } from 'vue';
import { Dices, LoaderCircle, TriangleAlert, X } from '@lucide/vue';
import * as api from '../../lib/api';
import type { ChangeKeyRequest, KeyRef } from '../../lib/types';
import { normalizeHex } from '../../lib/hex';
import { app, call, refreshVault, tagUid } from '../../state/app';
import { knownKey, randomKeyHex, rememberKey } from '../../state/knownKeys';
import { toast } from '../../state/toasts';
import { plainError } from '../../lib/plainErrors';
import { activeKey, keyStates, type KeyNo } from '../chipState';
import { keyShort } from '../keys';
import KeyMark from '../KeyMark.vue';
import { keyVersions, readKeyVersion, savedKey } from './keyFacts';

const props = defineProps<{ keyNo: KeyNo }>();
const emit = defineEmits<{ done: []; cancel: [] }>();
const id = useId();

const newHex = ref(randomKeyHex());
const currentHex = ref('');
const phrase = ref('');
const busy = ref(false);
const error = ref<string | null>(null);

const clean = (h: string) => normalizeHex(h);
const newOk = computed(() => /^[0-9A-F]{32}$/.test(clean(newHex.value)));
const vaultOpen = computed(() => !!app.vault?.unlocked);

/** Where the current value of key 1–4 comes from (ChangeKey needs it), or null when it must be typed. */
const oldRef = computed<KeyRef | null>(() => {
  if (props.keyNo === 0) return null;
  const k = knownKey(props.keyNo);
  if (k) return { kind: 'hex', hex: k.hex };
  if (keyStates.value[props.keyNo] === 'factory') return { kind: 'default' };
  if (vaultOpen.value && tagUid.value && savedKey(props.keyNo).current) return { kind: 'vault', uid: tagUid.value, keyNo: props.keyNo };
  return /^[0-9A-F]{32}$/.test(clean(currentHex.value)) ? { kind: 'hex', hex: clean(currentHex.value) } : null;
});
const needsCurrent = computed(() => props.keyNo !== 0 && !knownKey(props.keyNo) && keyStates.value[props.keyNo] !== 'factory' && !(vaultOpen.value && savedKey(props.keyNo).current));
const needsPhrase = computed(() => props.keyNo === 0 && !vaultOpen.value);

const blocked = computed<string | null>(() => {
  if (activeKey.value !== 0) return `Needs ${keyShort(0)} unlocked`;
  if (!newOk.value) return 'New key: 32 hex';
  if (props.keyNo !== 0 && !oldRef.value) return 'Current value: 32 hex';
  if (needsPhrase.value && phrase.value !== api.CONFIRM.noBackup) return `Type ${api.CONFIRM.noBackup}`;
  return null;
});

async function apply() {
  if (blocked.value || busy.value) return;
  busy.value = true;
  error.value = null;
  const hex = clean(newHex.value);
  const v = keyVersions[props.keyNo]?.value ?? 0;
  const req: ChangeKeyRequest = {
    keyNo: props.keyNo,
    newKey: { kind: 'hex', hex },
    oldKey: oldRef.value,
    newKeyVersion: v >= 255 ? 1 : v + 1,
    masterKey: null,
    note: null,
  };
  try {
    const r = await call(() => api.keyChange(req, vaultOpen.value ? [] : ['no_backup']));
    rememberKey(props.keyNo, hex, 'replaced');
    if (r.savedToVault) void refreshVault();
    void readKeyVersion(props.keyNo);
    toast('ok', `${keyShort(props.keyNo)} replaced`, r.savedToVault ? 'Saved to Your keys.' : 'Not in Your keys: the value is only in this window.');
    emit('done');
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="editor">
    <div class="flex items-center gap-2">
      <KeyMark :key-no="keyNo" :length="26" />
      <p class="flex-1 text-[12.5px] font-semibold">Replace {{ keyShort(keyNo) }}</p>
      <button type="button" class="btn btn-ghost btn-sm btn-icon" aria-label="Close editor" @click="emit('cancel')"><X :size="14" /></button>
    </div>

    <div class="mt-3 space-y-2.5">
      <div>
        <label class="label" :for="`rk-new-${id}`">New value</label>
        <div class="flex gap-1.5">
          <input
            :id="`rk-new-${id}`"
            v-model="newHex"
            class="input mono min-w-0 flex-1 text-[12px]"
            :class="{ invalid: !!newHex && !newOk }"
            autocomplete="off"
            spellcheck="false"
            :disabled="busy"
          />
          <button type="button" class="btn btn-sm btn-icon" title="Random" aria-label="Random value" :disabled="busy" @click="newHex = randomKeyHex()"><Dices :size="14" /></button>
        </div>
      </div>

      <div v-if="needsCurrent">
        <label class="label" :for="`rk-cur-${id}`">Current value</label>
        <input :id="`rk-cur-${id}`" v-model="currentHex" class="input mono text-[12px]" placeholder="32 hex" autocomplete="off" spellcheck="false" :disabled="busy" />
      </div>

      <p v-if="vaultOpen" class="note info">Saved to Your keys first.</p>
      <template v-else>
        <p class="note warn"><TriangleAlert :size="14" class="mt-0.5 shrink-0" /><span>Not saved to Your keys: copy the value.</span></p>
        <div v-if="needsPhrase">
          <label class="label" :for="`rk-nb-${id}`">Type <span class="mono font-semibold text-danger">{{ api.CONFIRM.noBackup }}</span></label>
          <input :id="`rk-nb-${id}`" v-model="phrase" class="input mono" autocomplete="off" spellcheck="false" :disabled="busy" />
        </div>
      </template>
    </div>

    <p v-if="error" class="mt-2 text-[12px] text-danger" role="status">{{ error }}</p>

    <div class="mt-3 flex items-center justify-end gap-2">
      <button type="button" class="btn btn-sm" :disabled="busy" @click="emit('cancel')">Cancel</button>
      <button type="button" class="btn btn-sm btn-primary" :disabled="!!blocked || busy" :title="blocked ?? undefined" @click="apply">
        <LoaderCircle v-if="busy" :size="13" class="spin" /> Replace {{ keyShort(keyNo) }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.editor {
  animation: open 0.2s ease-out;
}
.note {
  display: flex;
  gap: 7px;
  font-size: 12px;
  line-height: 1.45;
}
.note.warn {
  color: var(--c-warn);
}
.note.info {
  color: var(--c-muted);
}
@keyframes open {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .editor {
    animation: none;
  }
}
</style>
