<script setup lang="ts">
// VaultUnlock: a compact password form that unlocks "Your keys" (the vault)
// in place, so a task does not have to be left (leaving a task discards its
// state). Renders nothing once the keys are unlocked. Enter in the password
// field unlocks (it is handled on the field, so a surrounding WizardShell does
// not treat it as Continue).
//
// Props
//   title?:  string   bold first line (e.g. "Unlock Your keys")
//   reason?: string   one plain sentence: why the keys are needed here
//   boxed?:  boolean  draw it as a framed panel (default false)
// Events
//   unlocked          emitted once the vault is open and its entries are loaded
// Slots
//   missing           replaces the default "no keys file yet" message
import { computed, ref, useId } from 'vue';
import { LoaderCircle, LockOpen, Vault } from '@lucide/vue';
import * as api from '../lib/api';
import { isDemo } from '../lib/bridge';
import { plainError } from '../lib/plainErrors';
import { app, call, openVault, refreshVault } from '../state/app';

withDefaults(defineProps<{ title?: string; reason?: string; boxed?: boolean }>(), { boxed: false });
const emit = defineEmits<{ unlocked: [] }>();

const inputId = `vault-unlock-${useId()}`;
const password = ref('');
const busy = ref(false);
const error = ref<string | null>(null);
const unlocked = computed(() => !!app.vault?.unlocked);
const exists = computed(() => !!app.vault?.exists && !!app.vault.path);

async function unlock() {
  const path = app.vault?.path;
  if (!path || !password.value || busy.value) return;
  busy.value = true;
  error.value = null;
  try {
    await call(() => api.vaultOpen(path, password.value));
    password.value = '';
    await refreshVault();
    emit('unlocked');
  } catch (e) {
    error.value = plainError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div v-if="!unlocked" :class="boxed ? 'rounded-lg border border-line bg-surface-2 p-3' : ''">
    <template v-if="exists">
      <p v-if="title" class="font-medium">{{ title }}</p>
      <p v-if="reason" class="mb-2 text-muted" :class="{ 'mt-0.5': title }">{{ reason }}</p>
      <form class="flex max-w-md items-start gap-2" @submit.prevent="unlock">
        <div class="flex-1">
          <label class="sr-only" :for="inputId">Password of Your keys</label>
          <input
            :id="inputId"
            v-model="password"
            type="password"
            class="input"
            :class="{ invalid: !!error }"
            placeholder="Password of Your keys"
            autocomplete="current-password"
            :disabled="busy"
            @keydown.enter.prevent="unlock"
          />
          <p v-if="error" class="field-error">{{ error }}</p>
          <p v-else-if="isDemo" class="help text-violet">Demo: the password is <span class="mono font-semibold">demo-password</span>.</p>
        </div>
        <button type="submit" class="btn btn-primary" :disabled="!password || busy">
          <LoaderCircle v-if="busy" :size="14" class="spin" />
          <LockOpen v-else :size="14" />
          Unlock
        </button>
      </form>
    </template>
    <slot v-else name="missing">
      <p class="font-medium">You have no keys file yet</p>
      <p class="mt-0.5 text-muted">Your keys are kept in an encrypted file on this computer. Create one in “Your keys” first.</p>
      <button type="button" class="btn btn-sm mt-2" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
    </slot>
  </div>
</template>
