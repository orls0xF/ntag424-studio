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
  if (password.value.length < MIN_PASSWORD) return `Use at least ${MIN_PASSWORD} characters.`;
  if (password.value !== password2.value) return 'The two passwords are not the same.';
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
  return path.value ? 'Create the file' : 'Choose where to save it…';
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
  if (err.code === 'vault' && /wrong password/i.test(err.message)) return 'That password is not right. Try again.';
  if (err.code === 'vault' && /exists/i.test(err.message)) return 'A file already exists there. Choose another name, or open that file instead.';
  if (err.code === 'io' && /not found/i.test(err.message)) return 'The file was not found. Choose it again.';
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
        <p class="font-semibold">Your keys file is unlocked</p>
        <p class="text-muted">The new keys will be saved in <span class="mono break-all text-fg">{{ app.vault?.path }}</span>.</p>
      </div>
    </div>

    <!-- Unlock an existing file -->
    <form v-else-if="mode === 'unlock'" class="space-y-3" @submit.prevent>
      <p>Your <Explain term="vault">keys file</Explain> is locked. Enter its password to unlock it.</p>
      <dl class="dl">
        <dt>File</dt>
        <dd class="mono break-all">{{ path }}</dd>
      </dl>
      <div class="max-w-sm">
        <label class="label" for="vg-pw">Password</label>
        <input id="vg-pw" v-model="password" type="password" class="input" autocomplete="off" autofocus :disabled="busy" />
      </div>
      <p v-if="isDemo && path.endsWith('/ntag424.vault')" class="text-xs text-violet">Demo mode: the password is <span class="mono font-semibold">demo-password</span>.</p>
      <div class="flex flex-wrap gap-2">
        <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseExisting"><FolderOpen :size="13" /> Use another file…</button>
        <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseNew"><FilePlus :size="13" /> Create a new file instead…</button>
      </div>
    </form>

    <!-- Create a new file -->
    <form v-else class="space-y-3" @submit.prevent>
      <p>
        {{ app.vault?.exists ? 'Create a new' : 'You do not have a' }} <Explain term="vault">keys file</Explain>{{ app.vault?.exists ? '.' : ' yet. Create one now.' }}
        It is an encrypted file on this computer, locked with a password you choose.
      </p>
      <dl class="dl">
        <dt>File</dt>
        <dd>
          <span v-if="path" class="mono break-all">{{ path }}</span>
          <span v-else class="text-muted">Not chosen yet</span>
          <button type="button" class="btn btn-sm ml-2" :disabled="busy" @click="chooseNew">{{ path ? 'Change…' : 'Choose…' }}</button>
        </dd>
      </dl>
      <div class="grid max-w-xl grid-cols-2 gap-3">
        <div>
          <label class="label" for="vg-new">New password</label>
          <input id="vg-new" v-model="password" type="password" class="input" autocomplete="new-password" :disabled="busy" />
        </div>
        <div>
          <label class="label" for="vg-new2">Repeat the password</label>
          <input id="vg-new2" v-model="password2" type="password" class="input" autocomplete="new-password" :disabled="busy" />
        </div>
      </div>
      <p class="help">At least {{ MIN_PASSWORD }} characters. Nobody can recover a forgotten password, so keep it somewhere safe.</p>
      <p v-if="password && passwordProblem" class="field-error">{{ passwordProblem }}</p>
      <button type="button" class="btn btn-ghost btn-sm" :disabled="busy" @click="chooseExisting"><FolderOpen :size="13" /> I already have a keys file…</button>
    </form>

    <p v-if="error" class="field-error" role="alert">{{ error }}</p>

    <RiskNotice variant="warning" title="Back up this file">
      It will be the only place where the new keys are kept. If it is lost, or you forget its password, nobody can change this tag’s keys
      again. You can make a backup at the end.
    </RiskNotice>
  </div>
</template>
