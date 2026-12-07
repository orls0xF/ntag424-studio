<script setup lang="ts">
// UnlockKey: unlocks one key of the tag on the reader (one authentication
// attempt per press, never automatic). The key comes from:
//   Factory key   the key every new tag ships with (all zeros)
//   Your keys     the key saved for this tag in the vault (unlocked in place when needed)
//   Paste         typed or pasted by hand (32 hex characters; hidden unless shown, cleared after the try)
// It says, in plain words, that a refused key counts as a wrong try on the tag
// and that only one key can be unlocked at a time (unlocking this one locks the
// other). When this key is the unlocked one it shows "Lock again" instead.
//
// Props
//   keyNo:  0..4
// Events
//   unlocked   the tag accepted the key
//   failed     the tag refused it (or the attempt failed)
import { computed, ref, useId, watch } from 'vue';
import { Eye, EyeOff, KeyRound, LoaderCircle, Lock, LockOpen } from '@lucide/vue';
import type { KeyRef } from '../lib/types';
import { normalizeHex } from '../lib/hex';
import { app, tagUid } from '../state/app';
import Explain from '../components/Explain.vue';
import VaultUnlock from '../components/VaultUnlock.vue';
import { activeKey, keyStates, lockAgain, present, unlock, type KeyNo } from './chipState';
import { keyColor, keyInk, keyLabel, keyShort } from './keys';

const props = defineProps<{ keyNo: KeyNo }>();
const emit = defineEmits<{ unlocked: []; failed: [] }>();

type Source = 'factory' | 'vault' | 'paste';
const inputId = `unlock-paste-${useId()}`;

const entry = computed(() => (tagUid.value ? (app.vaultEntries.find((e) => e.uid === tagUid.value) ?? null) : null));
const saved = computed(() => entry.value?.keys.some((k) => k.keyNo === props.keyNo && (k.status === 'active' || k.status === 'pending')) ?? false);

function defaultSource(): Source {
  if (app.vault?.unlocked && saved.value) return 'vault';
  return keyStates.value[props.keyNo] === 'custom' ? 'vault' : 'factory';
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

const cleanHex = computed(() => normalizeHex(hex.value));
const hexValid = computed(() => /^[0-9A-F]{32}$/.test(cleanHex.value));

const keyRef = computed<KeyRef | null>(() => {
  if (source.value === 'factory') return { kind: 'default' };
  if (source.value === 'paste') return hexValid.value ? { kind: 'hex', hex: cleanHex.value } : null;
  if (!app.vault?.unlocked || !tagUid.value || !saved.value) return null;
  return { kind: 'vault', uid: tagUid.value, keyNo: props.keyNo };
});

const isActive = computed(() => activeKey.value === props.keyNo);
/** Your keys (or an earlier try) says this key is no longer the factory key: trying it would cost a wrong try. */
const factoryWillFail = computed(() => source.value === 'factory' && (keyStates.value[props.keyNo] === 'custom' || ownSaved.value));
/** An own key (not the factory one) is saved as in use for this slot. */
const ownSaved = computed(() => entry.value?.keys.some((k) => k.keyNo === props.keyNo && k.status === 'active' && k.version > 0) ?? false);
const canTry = computed(() => present.value && !!keyRef.value && !busy.value);

async function attempt() {
  if (!canTry.value || !keyRef.value) return;
  busy.value = true;
  message.value = null;
  try {
    const r = await unlock(props.keyNo, keyRef.value);
    if (r.ok) {
      message.value = null;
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
  <div class="unlock" :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <!-- This key is unlocked -->
    <div v-if="isActive" class="active-box">
      <div class="flex items-center gap-2.5">
        <span class="badge"><LockOpen :size="16" :stroke-width="2.4" /></span>
        <p class="font-semibold" :style="{ color: keyInk(keyNo) }">{{ keyLabel(keyNo) }} is unlocked</p>
      </div>
      <p class="mt-2 text-[12px] text-muted">Everything it opens is shown on the chip. Only one key can be unlocked at a time.</p>
      <button type="button" class="btn btn-sm mt-2.5 w-full" :disabled="busy" @click="relock">
        <LoaderCircle v-if="busy" :size="13" class="spin" /><Lock v-else :size="13" /> Lock again
      </button>
    </div>

    <template v-else>
      <div class="seg w-full" role="group" aria-label="Where the key comes from">
        <button type="button" class="flex-1" :aria-pressed="source === 'factory'" @click="source = 'factory'">Factory key</button>
        <button type="button" class="flex-1" :aria-pressed="source === 'vault'" @click="source = 'vault'">Your keys</button>
        <button type="button" class="flex-1" :aria-pressed="source === 'paste'" @click="source = 'paste'">Paste</button>
      </div>

      <div class="mt-2.5 text-[12.5px]">
        <p v-if="factoryWillFail" class="text-warn" role="note">
          {{ ownSaved ? 'Your keys says this key was changed.' : 'This tag already refused the factory key here.' }}
          The factory key will most likely be refused, and that counts as a <Explain term="wrong try">wrong try</Explain>.
        </p>
        <p v-else-if="source === 'factory'" class="text-muted">
          Tries the <Explain term="factory keys">factory key</Explain>, the one every new tag ships with.
        </p>
        <template v-else-if="source === 'vault'">
          <VaultUnlock v-if="!app.vault?.unlocked" reason="Unlock your keys file to use the key saved for this tag." boxed />
          <p v-else-if="!tagUid" class="text-warn">This tag hides its serial number, so the app cannot find its saved keys. Paste the key instead.</p>
          <p v-else-if="!saved" class="text-muted">No {{ keyShort(keyNo) }} is saved for this tag in your keys file.</p>
          <p v-else class="text-muted">Uses {{ keyShort(keyNo) }} saved for this tag in your keys file.</p>
        </template>
        <div v-else>
          <label class="sr-only" :for="inputId">{{ keyShort(keyNo) }}, 32 hex characters</label>
          <div class="relative">
            <input
              :id="inputId"
              v-model="hex"
              :type="reveal ? 'text' : 'password'"
              class="input pr-9 font-mono text-[12px]"
              :class="{ invalid: hex.length > 0 && !hexValid }"
              placeholder="32 hex characters"
              autocomplete="off"
              spellcheck="false"
              @keydown.enter.prevent="attempt"
            />
            <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="reveal ? 'Hide the key' : 'Show the key'" @click="reveal = !reveal">
              <EyeOff v-if="reveal" :size="13" /><Eye v-else :size="13" />
            </button>
          </div>
          <p v-if="hex.length > 0 && !hexValid" class="field-error">A key is 32 hex characters (0-9, A-F).</p>
        </div>
      </div>

      <button type="button" class="unlock-btn mt-3" :disabled="!canTry" @click="attempt">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        <KeyRound v-else :size="14" :stroke-width="2.4" />
        {{ factoryWillFail ? 'Try the factory key anyway' : `Unlock ${keyLabel(keyNo)}` }}
      </button>

      <p v-if="message" class="mt-2 text-[12.5px]" :class="message.tone === 'error' ? 'text-danger' : 'text-ok'" role="status">{{ message.text }}</p>

      <ul class="notes">
        <li>One try per press. A key the tag refuses counts as a <Explain term="wrong try">wrong try</Explain> on the tag.</li>
        <li v-if="activeKey !== null">Only one key can be unlocked at a time: this locks {{ keyShort(activeKey) }}.</li>
        <li v-else>Only one key can be unlocked at a time.</li>
      </ul>
    </template>
  </div>
</template>

<style scoped>
.active-box {
  padding: 10px 12px;
  border-radius: 12px;
  border: 1px solid color-mix(in srgb, var(--kc) 45%, transparent);
  background: color-mix(in srgb, var(--kc) 10%, transparent);
  box-shadow: 0 0 22px -10px var(--kc);
}
.badge {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 10px;
  color: #11151b;
  background: var(--kc);
  flex-shrink: 0;
}
.unlock-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  width: 100%;
  height: 34px;
  border-radius: 10px;
  font-size: 13px;
  font-weight: 650;
  color: #11151b;
  background: var(--kc);
  box-shadow: 0 6px 18px -8px var(--kc), inset 0 1px 0 rgb(255 255 255 / 0.35);
  cursor: pointer;
  transition: filter 0.15s, opacity 0.15s;
}
.unlock-btn:hover:not(:disabled) {
  filter: brightness(1.08);
}
.unlock-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.notes {
  margin-top: 10px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 11.5px;
  color: var(--c-subtle);
}
.notes li {
  padding-left: 12px;
  position: relative;
}
.notes li::before {
  content: '';
  position: absolute;
  left: 2px;
  top: 7px;
  width: 4px;
  height: 4px;
  border-radius: 9px;
  background: currentColor;
}
</style>
