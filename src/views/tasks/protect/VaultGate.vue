<script setup lang="ts">
// VaultGate: gets "Your keys" (the vault) unlocked right inside a task. It shows
// the unlocked state, or a password field to unlock the existing file, or a
// short form to create a new one, in plain words. It has no button of its own:
// the parent calls `submit()` from its Continue button (Enter works too).
//
// Exposed
//   submit(): Promise<boolean>  unlocks or creates the file; true when the vault is unlocked afterwards
//   canSubmit: boolean          the form is complete (or the vault is already unlocked)
//   actionLabel: string         label for the parent's button: 'Continue', 'Unlock' or 'Create the file'
//   busy: boolean               a request is running
import { computed, ref, watch } from 'vue';
import { FilePlus, FolderOpen, LockOpen } from '@lucide/vue';
import * as api from '../../../lib/api';
import { isDemo } from '../../../lib/bridge';
import { pickVaultToCreate, pickVaultToOpen } from '../../../lib/dialogs';
import { toAppError } from '../../../lib/errors';
import { plainError } from '../../../lib/plainErrors';
import { app, call, refreshVault } from '../../../state/app';
import Explain from '../../../components/Explain.vue';
import RiskNotice from '../../../components/RiskNotice.vue';

const MIN_PASSWORD = 8;

const unlocked = computed(() => !!app.vault?.unlocked);
const mode = ref<'unlock' | 'create'>('create');
const path = ref('');
/** The user picked a file or a mode: stop following the app's vault status. */
const touched = ref(false);
const password = ref('');
const password2 = ref('');
const busy = ref(false);
const error = ref<string | null>(null);

watch(
  () => [app.vault?.path, app.vault?.exists] as const,
  ([p, exists]) => {
    if (touched.value) return;
    mode.value = p && exists ? 'unlock' : 'create';
    path.value = p && exists ? p : '';
  },
  { immediate: true },
);

const passwordProblem = computed(() => {
  if (mode.value === 'unlock') return null;
  if (password.value.length < MIN_PASSWORD) return `At least ${MIN_PASSWORD} characters`;
  if (password.value !== password2.value) return 'Passwords differ';
  return null;
});

const canSubmit = computed(() => {
  if (unlocked.value) return true;
  if (!path.value) return mode.value === 'create';
  return mode.value === 'unlock' ? password.value.length > 0 : !passwordProblem.value;
});

const actionLabel = computed(() => {
  if (unlocked.value) return 'Continue';
  if (mode.value === 'unlock') return 'Unlock';
  return path.value ? 'Create file' : 'Choose location…';
});

async function chooseNew() {
  const p = await pickVaultToCreate();
  if (!p) return;
  touched.value = true;
  mode.value = 'create';
  path.value = p;
  error.value = null;
}
async function chooseExisting() {
  const p = await pickVaultToOpen(app.vault?.path);
  if (!p) return;
  touched.value = true;
  mode.value = 'unlock';
  path.value = p;
  password.value = '';
  error.value = null;
}

function vaultError(e: unknown): string {
  const err = toAppError(e);
  if (err.code === 'vault' && /exists/i.test(err.message)) return 'File already exists';
  if (err.code === 'io' && /not found/i.test(err.message)) return 'File not found';
  return plainError(err);
}

async function submit(): Promise<boolean> {
  if (unlocked.value) return true;
  if (mode.value === 'create' && !path.value) {
    await chooseNew();
    return false;
  }
  if (!canSubmit.value || busy.value) return false;
  busy.value = true;
  error.value = null;
  try {
    const pw = password.value;
    const p = path.value;
    await call(() => (mode.value === 'create' ? api.vaultCreate(p, pw) : api.vaultOpen(p, pw)));
    password.value = '';
    password2.value = '';
    await refreshVault();
    return !!app.vault?.unlocked;
  } catch (e) {
    error.value = vaultError(e);
    password.value = '';
    password2.value = '';
    return false;
  } finally {
    busy.value = false;
  }
}

defineExpose({ submit, canSubmit, actionLabel, busy });
</script>

<template>
  <div class="space-y-4">
    <!-- Unlocked -->
    <div v-if="unlocked" class="banner banner-ok">
      <LockOpen :size="18" class="mt-0.5 shrink-0 text-ok" />
      <div class="min-w-0">
        <p class="font-semibold">Unlocked</p>
        <p class="text-muted"><span class="mono break-all text-fg">{{ app.vault?.path }}</span></p>
      </div>
    </div>

    <!-- Unlock an existing file -->
    <form v-else-if="mode === 'unlock'" class="space-y-3" @submit.prevent>
      <p><Explain term="vault">Your keys</Explain>: locked</p>
      <dl class="dl">
        <dt>File</dt>
        <dd class="mono break-all">{{ path }}</dd>
      </dl>
      <div class="max-w-sm">
        <label class="label" for="vg-pw">Password</label>
        <input id="vg-pw" v-model="password" type="password" class="input" autocomplete="off" autofocus :disabled="busy" />
      </div>
      <p v-if="isDemo && path.endsWith('/ntag424.vault')" class="text-xs text-violet">Demo password: <span class="mono font-semibold">demo-password</span></p>
      <div class="flex flex-wrap gap-2">
        <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseExisting"><FolderOpen :size="13" /> Other file…</button>
        <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseNew"><FilePlus :size="13" /> New file…</button>
      </div>
    </form>

    <!-- Create a new file -->
    <form v-else class="space-y-3" @submit.prevent>
      <p>New <Explain term="vault">keys file</Explain></p>
      <dl class="dl">
        <dt>File</dt>
        <dd>
          <span v-if="path" class="mono break-all">{{ path }}</span>
          <span v-else class="text-muted">Not chosen</span>
          <button type="button" class="btn btn-sm ml-2" :disabled="busy" @click="chooseNew">{{ path ? 'Change…' : 'Choose…' }}</button>
        </dd>
      </dl>
      <div class="grid max-w-xl grid-cols-2 gap-3">
        <div>
          <label class="label" for="vg-new">New password</label>
          <input id="vg-new" v-model="password" type="password" class="input" autocomplete="new-password" :disabled="busy" />
        </div>
        <div>
          <label class="label" for="vg-new2">Repeat password</label>
          <input id="vg-new2" v-model="password2" type="password" class="input" autocomplete="new-password" :disabled="busy" />
        </div>
      </div>
      <p class="help">Min. {{ MIN_PASSWORD }} characters. Not recoverable.</p>
      <p v-if="password && passwordProblem" class="field-error">{{ passwordProblem }}</p>
      <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseExisting"><FolderOpen :size="13" /> Open existing file…</button>
    </form>

    <p v-if="error" class="field-error" role="alert">{{ error }}</p>

    <RiskNotice variant="warning" title="Only copy of the new keys">Back it up at the end.</RiskNotice>
  </div>
</template>
