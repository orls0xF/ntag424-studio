<script setup lang="ts">
// UnlockKey: unlocks one key of the tag on the reader (one authentication
// attempt per press, never automatic). The key comes from:
//   Factory key   the key every new tag ships with (all zeros)
//   Your keys     the key saved for this tag in the vault (unlocked in place when needed)
//   Paste         typed or pasted by hand (32 hex characters; hidden unless shown, cleared after the try)
//   Known         the value this window already has (typed or set with Replace earlier): nothing to type
// The button's tooltip says that each press is one try counted by the tag, and
// which unlocked key it locks. When this key is the unlocked one it shows
// "Lock again" instead. It lives in an ACTIONS zone (or the unlock dialog).
//
// Props
//   keyNo:  0..4
// Events
//   unlocked   the tag accepted the key
//   failed     the tag refused it (or the attempt failed)
import { computed, ref, useId, watch } from 'vue';
import { Eye, EyeOff, LoaderCircle, Lock } from '@lucide/vue';
import KeyMark from './KeyMark.vue';
import type { KeyRef } from '../lib/types';
import { normalizeHex } from '../lib/hex';
import { app, tagUid } from '../state/app';
import VaultUnlock from '../components/VaultUnlock.vue';
import { FACTORY_KEY_HEX, isFactoryRecord, knownKey, rememberKey } from '../state/knownKeys';
import { activeKey, keyStates, lockAgain, present, unlock, type KeyNo } from './chipState';
import { keyColor, keyShort } from './keys';
import { keyVersions } from './keysui/keyFacts';

const props = defineProps<{ keyNo: KeyNo }>();
const emit = defineEmits<{ unlocked: []; failed: [] }>();

type Source = 'factory' | 'vault' | 'paste' | 'known';
const inputId = `unlock-paste-${useId()}`;

const entry = computed(() => (tagUid.value ? (app.vaultEntries.find((e) => e.uid === tagUid.value) ?? null) : null));
const saved = computed(() => entry.value?.keys.some((k) => k.keyNo === props.keyNo && (k.status === 'active' || k.status === 'pending')) ?? false);

/** A non-factory value of this key the window already has (typed or replaced). */
const known = computed(() => {
  const k = knownKey(props.keyNo);
  return k && k.source !== 'factory' ? k : null;
});

function defaultSource(): Source {
  if (known.value) return 'known';
  if (knownKey(props.keyNo)?.source === 'factory') return 'factory';
  if (app.vault?.unlocked && saved.value) return 'vault';
  // A key version other than 00 (the factory version) means the key was replaced.
  return keyStates.value[props.keyNo] === 'custom' || (keyVersions[props.keyNo]?.value ?? 0) > 0 ? 'vault' : 'factory';
}
const source = ref<Source>(defaultSource());
const hex = ref('');
const reveal = ref(false);
const busy = ref(false);
const message = ref<{ tone: 'ok' | 'error'; text: string } | null>(null);

watch(
  () => props.keyNo,
  () => {
    source.value = defaultSource();
    hex.value = '';
    reveal.value = false;
    message.value = null;
  },
);

// The key version arrives after the panel opened: pick Your keys for a replaced key, unless something was tried.
watch(
  () => keyVersions[props.keyNo]?.value,
  () => {
    if (source.value === 'factory' && !message.value && !busy.value) source.value = defaultSource();
  },
);

// A new choice of source: the last try's result no longer applies to it.
watch(source, () => (message.value = null));
watch(known, (k) => {
  if (source.value === 'known' && !k) source.value = defaultSource();
});

const cleanHex = computed(() => normalizeHex(hex.value));
const hexValid = computed(() => /^[0-9A-F]{32}$/.test(cleanHex.value));

const keyRef = computed<KeyRef | null>(() => {
  if (source.value === 'factory') return { kind: 'default' };
  if (source.value === 'paste') return hexValid.value ? { kind: 'hex', hex: cleanHex.value } : null;
  if (source.value === 'known') return known.value ? { kind: 'hex', hex: known.value.hex } : null;
  if (!app.vault?.unlocked || !tagUid.value || !saved.value) return null;
  return { kind: 'vault', uid: tagUid.value, keyNo: props.keyNo };
});

const isActive = computed(() => activeKey.value === props.keyNo);
/** Your keys (or an earlier try) says this key is no longer the factory key: trying it would cost a wrong try. */
const factoryWillFail = computed(() => source.value === 'factory' && (keyStates.value[props.keyNo] === 'custom' || ownSaved.value));
/** An own key (not the factory one) is saved as in use for this slot. */
const ownSaved = computed(() => entry.value?.keys.some((k) => k.keyNo === props.keyNo && k.status === 'active' && !isFactoryRecord(k)) ?? false);
// Advanced (collapsed): AuthenticateNonFirst inside the session, PCDCap2 bytes.
const nonFirst = ref(false);
const pcdCap2 = ref('');
const capValid = computed(() => /^([0-9A-F]{2}){0,6}$/.test(normalizeHex(pcdCap2.value)));
const canTry = computed(() => present.value && !!keyRef.value && !busy.value && capValid.value);
const tip = computed(() => `One try, counted by the tag${activeKey.value !== null ? `. Locks ${keyShort(activeKey.value)}` : ''}`);

async function attempt() {
  if (!canTry.value || !keyRef.value) return;
  busy.value = true;
  message.value = null;
  try {
    const cap = normalizeHex(pcdCap2.value);
    const r = await unlock(props.keyNo, keyRef.value, { nonFirst: nonFirst.value && activeKey.value !== null, pcdCap2: cap || null });
    if (r.ok) {
      message.value = null;
      if (source.value === 'factory') rememberKey(props.keyNo, FACTORY_KEY_HEX, 'factory');
      else if (source.value === 'paste') rememberKey(props.keyNo, cleanHex.value, 'typed');
      emit('unlocked');
    } else {
      message.value = { tone: 'error', text: r.message };
      emit('failed');
    }
  } finally {
    busy.value = false;
    hex.value = '';
    reveal.value = false;
  }
}

async function relock() {
  busy.value = true;
  try {
    await lockAgain();
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="unlock" :style="{ '--kc': keyColor(keyNo) }">
    <button v-if="isActive" type="button" class="btn w-full" :disabled="busy" @click="relock">
      <LoaderCircle v-if="busy" :size="13" class="spin" /><Lock v-else :size="13" /> Lock {{ keyShort(keyNo) }}
    </button>

    <template v-else>
      <div class="seg w-full" role="group" aria-label="Key source">
        <button v-if="known" type="button" class="flex-1" :aria-pressed="source === 'known'" :title="`Value ${known.source} in this window`" @click="source = 'known'">Known</button>
        <button type="button" class="flex-1" :aria-pressed="source === 'factory'" @click="source = 'factory'">Factory</button>
        <button type="button" class="flex-1" :aria-pressed="source === 'vault'" @click="source = 'vault'">Your keys</button>
        <button type="button" class="flex-1" :aria-pressed="source === 'paste'" @click="source = 'paste'">Paste</button>
      </div>

      <div class="mt-2 text-[12.5px]">
        <p v-if="message" class="mb-2" :class="message.tone === 'error' ? 'text-danger' : 'text-ok'" role="status">{{ message.text }}</p>
        <p v-if="factoryWillFail && !message" class="text-warn" role="note">{{ ownSaved ? 'Saved key is not factory' : 'Factory key refused before' }}</p>
        <template v-else-if="source === 'vault'">
          <VaultUnlock v-if="!app.vault?.unlocked" />
          <p v-else-if="!tagUid" class="text-warn">Random ID: UID hidden</p>
          <p v-else-if="!saved" class="text-muted">Not in Your keys</p>
        </template>
        <div v-else-if="source === 'paste'">
          <label class="sr-only" :for="inputId">{{ keyShort(keyNo) }}, 32 hex characters</label>
          <div class="relative">
            <input
              :id="inputId"
              v-model="hex"
              :type="reveal ? 'text' : 'password'"
              class="input pr-9 font-mono text-[12px]"
              :class="{ invalid: hex.length > 0 && !hexValid }"
              placeholder="32 hex"
              autocomplete="off"
              spellcheck="false"
              @keydown.enter.prevent="attempt"
            />
            <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="reveal ? 'Hide the key' : 'Show the key'" @click="reveal = !reveal">
              <EyeOff v-if="reveal" :size="13" /><Eye v-else :size="13" />
            </button>
          </div>
          <p v-if="hex.length > 0 && !hexValid" class="field-error">32 hex characters</p>
        </div>
      </div>

      <button type="button" class="unlock-btn mt-2" :disabled="!canTry" :title="tip" @click="attempt">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        <KeyMark v-else :key-no="keyNo" :length="30" />
        {{ factoryWillFail ? 'Unlock anyway' : `Unlock ${keyShort(keyNo)}` }}
      </button>

      <details class="mt-2 text-[12px]">
        <summary class="cursor-pointer text-subtle">Advanced</summary>
        <div class="mt-1.5 flex flex-wrap items-center gap-3">
          <label class="flex items-center gap-1.5" :title="activeKey === null ? 'Needs an unlocked key' : 'AuthenticateNonFirst: keeps TI and counter'">
            <input v-model="nonFirst" type="checkbox" class="checkbox" :disabled="activeKey === null" /> Non-first
          </label>
          <label class="flex flex-1 items-center gap-1.5">PCDCap2
            <input v-model="pcdCap2" class="input mono h-7 flex-1 text-[12px]" :class="{ invalid: !capValid }" placeholder="default" maxlength="17" autocomplete="off" spellcheck="false" :disabled="nonFirst && activeKey !== null" />
          </label>
        </div>
      </details>

    </template>
  </div>
</template>

<style scoped>
.unlock-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  width: 100%;
  height: 32px;
  border-radius: 8px;
  border: 1px solid color-mix(in srgb, var(--kc) 70%, black 10%);
  font-size: 12.5px;
  font-weight: 650;
  color: #11151b;
  background: var(--kc);
  cursor: pointer;
  transition: opacity 0.12s;
}
.unlock-btn:hover:not(:disabled) {
  opacity: 0.88;
}
.unlock-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
