<script setup lang="ts">
// Unlocks "Your keys" (the vault) in place, so a task does not have to be left
// to type the password. Shows a short note instead when no keys file exists.
import { computed, ref } from 'vue';
import { LoaderCircle, LockOpen } from '@lucide/vue';
import * as api from '../../../lib/api';
import { isDemo } from '../../../lib/bridge';
import { plainError } from '../../../lib/plainErrors';
import { app, call, refreshVault } from '../../../state/app';
import Explain from '../../../components/Explain.vue';

const password = ref('');
const busy = ref(false);
const error = ref<string | null>(null);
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
  } catch (e) {
    error.value = /wrong password/i.test(String((e as { message?: string }).message)) ? 'That password is not right. Try again.' : plainError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div v-if="exists">
    <p class="mb-2 text-muted"><Explain term="vault">Your keys</Explain> are locked. Type your password to use them.</p>
    <div class="flex max-w-md gap-2">
      <input
        v-model="password"
        type="password"
        class="input"
        aria-label="Password of Your keys"
        placeholder="Password"
        autocomplete="off"
        @keydown.enter.prevent="unlock"
      />
      <button type="button" class="btn" :disabled="!password || busy" @click="unlock">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        <LockOpen v-else :size="14" />
        Unlock
      </button>
    </div>
    <p v-if="error" class="field-error">{{ error }}</p>
    <p v-if="isDemo" class="help text-violet!">Demo: the password is <span class="mono font-semibold">demo-password</span>.</p>
  </div>
  <p v-else class="text-muted">
    You have not saved any keys on this computer yet, so there is nothing to use here. Choose another option.
  </p>
</template>
