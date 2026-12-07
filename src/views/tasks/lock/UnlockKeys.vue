<script setup lang="ts">
// Inline "unlock your keys" form for the Lock forever task, so the user does
// not have to leave the wizard (leaving a task discards its state).
// Shows nothing when the keys are already unlocked.
//
// Props
//   reason?: string   one plain sentence: why the keys are needed here
import { computed, ref } from 'vue';
import { LoaderCircle, LockOpen } from '@lucide/vue';
import * as api from '../../../lib/api';
import { isDemo } from '../../../lib/bridge';
import { plainError } from '../../../lib/plainErrors';
import { app, call, goTo, refreshVault } from '../../../state/app';
import Explain from '../../../components/Explain.vue';

defineProps<{ reason?: string }>();

const password = ref('');
const busy = ref(false);
const error = ref<string | null>(null);
const unlocked = computed(() => !!app.vault?.unlocked);
const exists = computed(() => !!app.vault?.path && !!app.vault.exists);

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
    error.value = /wrong password/i.test(String((e as { message?: string }).message ?? '')) ? 'That password is not right. Try again.' : plainError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div v-if="!unlocked" class="rounded-lg border border-line bg-surface-2 p-3">
    <template v-if="exists">
      <p class="font-medium">
        Unlock <Explain term="vault">your keys</Explain>
      </p>
      <p v-if="reason" class="mt-0.5 text-muted">{{ reason }}</p>
      <form class="mt-2 flex items-start gap-2" @submit.prevent="unlock">
        <div class="max-w-72 flex-1">
          <label class="sr-only" for="lock-unlock-pw">Password of your keys</label>
          <input
            id="lock-unlock-pw"
            v-model="password"
            type="password"
            class="input"
            :class="{ invalid: !!error }"
            placeholder="Password"
            autocomplete="current-password"
          />
          <p v-if="error" class="field-error">{{ error }}</p>
          <p v-else-if="isDemo" class="help text-violet">Demo: the password is <span class="mono font-semibold">demo-password</span>.</p>
        </div>
        <button type="submit" class="btn" :disabled="!password || busy">
          <LoaderCircle v-if="busy" :size="14" class="spin" /><LockOpen v-else :size="14" /> Unlock
        </button>
      </form>
    </template>
    <template v-else>
      <p class="font-medium">You have no keys file yet</p>
      <p class="mt-0.5 text-muted">
        {{ reason ?? 'Your keys are kept in an encrypted file on this computer.' }} Create one in “Your keys” first.
      </p>
      <button type="button" class="btn btn-sm mt-2" @click="goTo('vault')">Open Your keys</button>
    </template>
  </div>
</template>
