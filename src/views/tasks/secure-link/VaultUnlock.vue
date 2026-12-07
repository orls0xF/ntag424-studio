<script setup lang="ts">
// VaultUnlock: a compact password form to unlock "Your keys" without leaving
// the task. Emits `unlocked` once the vault is open and its entries are loaded.
import { ref } from 'vue';
import { LoaderCircle, LockOpen } from '@lucide/vue';
import * as api from '../../../lib/api';
import { isDemo } from '../../../lib/bridge';
import { plainError } from '../../../lib/plainErrors';
import { toAppError } from '../../../lib/errors';
import { app, refreshVault } from '../../../state/app';

const emit = defineEmits<{ unlocked: [] }>();

const password = ref('');
const busy = ref(false);
const error = ref<string | null>(null);

async function unlock() {
  const path = app.vault?.path;
  if (!path || !password.value || busy.value) return;
  busy.value = true;
  error.value = null;
  try {
    await api.vaultOpen(path, password.value);
    password.value = '';
    await refreshVault();
    emit('unlocked');
  } catch (e) {
    const err = toAppError(e);
    error.value = err.code === 'vault' && /password/i.test(err.message) ? 'That password is not right. Try again.' : plainError(err);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <form class="flex flex-wrap items-start gap-2" @submit.prevent="unlock">
    <div class="min-w-56 flex-1">
      <label class="label" for="sl-vault-pw">Password of Your keys</label>
      <input id="sl-vault-pw" v-model="password" type="password" class="input" :class="{ invalid: !!error }" autocomplete="current-password" :disabled="busy" />
      <p v-if="error" class="field-error">{{ error }}</p>
      <p v-else-if="isDemo" class="help text-violet">Demo password: <span class="mono">demo-password</span></p>
    </div>
    <button type="submit" class="btn btn-primary mt-5" :disabled="!password || busy">
      <LoaderCircle v-if="busy" :size="14" class="spin" />
      <LockOpen v-else :size="14" />
      Unlock
    </button>
  </form>
</template>
