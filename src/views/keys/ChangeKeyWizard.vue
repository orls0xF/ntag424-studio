<script setup lang="ts">
// Change-key wizard: choose the slot and the new key, review the backup
// (the new key is saved to the vault FIRST as pending), confirm, then show
// whether the tag accepted it and whether it was verified by re-authenticating.
import { computed, ref, watch } from 'vue';
import { Check, CircleCheck, CircleX, Dices, Eye, EyeOff, LoaderCircle, Lock, LockOpen, TriangleAlert } from '@lucide/vue';
import * as api from '../../lib/api';
import { CONFIRM } from '../../lib/api';
import type { AppError, ChangeKeyRequest, ChangeKeyResult, KeyRef } from '../../lib/types';
import { normalizeHex } from '../../lib/hex';
import { toAppError } from '../../lib/errors';
import { call, app, goTo, refreshVault, tagUid } from '../../state/app';
import { toastError } from '../../state/toasts';
import Modal from '../../components/Modal.vue';
import KeyRefPicker from '../../components/KeyRefPicker.vue';
import CopyButton from '../../components/CopyButton.vue';

const props = defineProps<{ open: boolean; initialSlot: number; currentVersions: (number | null)[] }>();
const emit = defineEmits<{ close: []; done: [result: ChangeKeyResult] }>();

type Step = 'key' | 'backup' | 'review' | 'result';
const STEPS: { id: Step; label: string }[] = [
  { id: 'key', label: 'New key' },
  { id: 'backup', label: 'Backup' },
  { id: 'review', label: 'Review' },
  { id: 'result', label: 'Result' },
];
const step = ref<Step>('key');

const slot = ref(0);
const source = ref<'random' | 'hex'>('random');
const newHex = ref('');
const showNew = ref(false);
const version = ref(1);
const note = ref('');
const oldKey = ref<KeyRef | null>({ kind: 'default' });
const oldValid = ref(true);
const masterKey = ref<KeyRef | null>(null);
const masterValid = ref(true);
const noBackup = ref('');
const generated = ref<string | null>(null);
const generatedStored = ref(false);
const showGenerated = ref(false);
const busy = ref(false);
const result = ref<ChangeKeyResult | null>(null);
const error = ref<AppError | null>(null);

watch(
  () => props.open,
  (o) => {
    if (!o) return;
    step.value = 'key';
    slot.value = props.initialSlot;
    source.value = 'random';
    newHex.value = '';
    showNew.value = false;
    note.value = '';
    noBackup.value = '';
    generated.value = null;
    generatedStored.value = false;
    showGenerated.value = false;
    result.value = null;
    error.value = null;
    oldKey.value = { kind: 'default' };
    masterKey.value = app.session?.keyNo === 0 ? null : { kind: 'default' };
    void refreshVault();
  },
);
watch(
  slot,
  (n) => {
    const cur = props.currentVersions[n];
    version.value = cur === null || cur === undefined ? 1 : Math.min(255, cur + 1);
  },
  { immediate: true },
);

const vaultUnlocked = computed(() => !!app.vault?.unlocked);
const hasKey0Session = computed(() => app.session?.keyNo === 0);
const newHexNorm = computed(() => normalizeHex(newHex.value));
const newHexError = computed(() => {
  if (source.value !== 'hex') return null;
  if (!/^[0-9A-F]*$/.test(newHexNorm.value)) return 'Only hex digits are allowed.';
  if (newHexNorm.value.length !== 32) return `${newHexNorm.value.length}/32 hex digits.`;
  return null;
});

const keyStepOk = computed(
  () =>
    !newHexError.value &&
    Number.isInteger(version.value) &&
    version.value >= 0 &&
    version.value <= 255 &&
    (slot.value === 0 || (oldKey.value !== null && oldValid.value)) &&
    (masterKey.value === null ? hasKey0Session.value : masterValid.value),
);
const backupOk = computed(() => {
  if (vaultUnlocked.value) return true;
  if (noBackup.value !== CONFIRM.noBackup) return false;
  return source.value === 'hex' || (!!generated.value && generatedStored.value);
});

async function toBackup() {
  step.value = 'backup';
}

// When the vault is locked, a random key must be generated here and shown once,
// otherwise it would be lost: the backend never returns it.
watch([step, vaultUnlocked, source], async ([s, unlocked, src]) => {
  if (s === 'backup' && !unlocked && src === 'random' && !generated.value) {
    try {
      generated.value = await api.keyGenerate();
    } catch (e) {
      toastError(toAppError(e), 'Generate key');
    }
  }
});

function keySourceLabel(k: KeyRef | null, none: string) {
  if (!k) return none;
  if (k.kind === 'default') return 'Factory default (16 × 00)';
  if (k.kind === 'hex') return 'Typed hex key';
  return `Vault: active key ${k.keyNo} of ${k.uid}`;
}

function buildRequest(): ChangeKeyRequest {
  let newKey: ChangeKeyRequest['newKey'];
  if (source.value === 'hex') newKey = { kind: 'hex', hex: newHexNorm.value };
  else if (!vaultUnlocked.value && generated.value) newKey = { kind: 'hex', hex: generated.value };
  else newKey = { kind: 'random' };
  return {
    keyNo: slot.value,
    newKey,
    oldKey: slot.value === 0 ? null : oldKey.value,
    newKeyVersion: version.value,
    masterKey: masterKey.value,
    note: note.value.trim() || null,
  };
}

async function submit() {
  busy.value = true;
  error.value = null;
  try {
    const req = buildRequest();
    const confirm = vaultUnlocked.value ? null : noBackup.value;
    result.value = await call(() => api.keyChange(req, confirm));
    emit('done', result.value);
  } catch (e) {
    error.value = toAppError(e);
  } finally {
    busy.value = false;
    step.value = 'result';
    void refreshVault();
  }
}

const stepIndex = computed(() => STEPS.findIndex((s) => s.id === step.value));
</script>

<template>
  <Modal :open="open" title="Change key" subtitle="ChangeKey (C4) in Full mode. Needs a session with key 0." size="lg" :persistent="busy" @close="emit('close')">
    <ol class="mb-5 flex items-center gap-2">
      <li v-for="(s, i) in STEPS" :key="s.id" class="flex items-center gap-2">
        <span
          class="flex size-6 items-center justify-center rounded-full text-xs font-semibold"
          :class="i < stepIndex ? 'bg-ok-soft text-ok' : i === stepIndex ? 'bg-accent text-accent-fg' : 'bg-surface-3 text-subtle'"
        >
          <Check v-if="i < stepIndex" :size="12" />
          <template v-else>{{ i + 1 }}</template>
        </span>
        <span class="text-xs" :class="i === stepIndex ? 'font-semibold text-fg' : 'text-subtle'">{{ s.label }}</span>
        <span v-if="i < STEPS.length - 1" class="h-px w-8 bg-line" />
      </li>
    </ol>

    <!-- Step 1: key -->
    <div v-if="step === 'key'" class="space-y-4">
      <div>
        <span class="label">Key slot</span>
        <div class="seg w-full" role="group" aria-label="Key slot">
          <button v-for="n in 5" :key="n" type="button" class="flex-1" :aria-pressed="slot === n - 1" @click="slot = n - 1">Key {{ n - 1 }}</button>
        </div>
      </div>
      <div>
        <div class="mb-1 flex items-center justify-between">
          <span class="label mb-0">New key</span>
          <div class="seg" role="group" aria-label="New key source">
            <button type="button" :aria-pressed="source === 'random'" @click="source = 'random'"><Dices :size="12" class="mr-1 inline" />Random</button>
            <button type="button" :aria-pressed="source === 'hex'" @click="source = 'hex'">Hex</button>
          </div>
        </div>
        <p v-if="source === 'random'" class="help mt-0">16 bytes from the operating system CSPRNG.</p>
        <div v-else>
          <div class="relative">
            <input v-model="newHex" :type="showNew ? 'text' : 'password'" class="input mono pr-9" :class="{ invalid: !!newHex && !!newHexError }" placeholder="32 hex digits" autocomplete="off" spellcheck="false" aria-label="New key hex" />
            <button type="button" class="btn btn-ghost btn-sm btn-icon absolute top-0.5 right-0.5" :aria-label="showNew ? 'Hide key' : 'Show key'" @click="showNew = !showNew">
              <EyeOff v-if="showNew" :size="14" /><Eye v-else :size="14" />
            </button>
          </div>
          <p v-if="newHex && newHexError" class="field-error">{{ newHexError }}</p>
        </div>
      </div>
      <div class="grid grid-cols-[140px_1fr] gap-3">
        <div>
          <label class="label" for="ck-ver">Key version</label>
          <input id="ck-ver" v-model.number="version" type="number" min="0" max="255" class="input mono" />
        </div>
        <div>
          <label class="label" for="ck-note">Note (stored in the vault)</label>
          <input id="ck-note" v-model="note" class="input" placeholder="e.g. production SDM key" />
        </div>
      </div>
      <KeyRefPicker v-if="slot !== 0" :key="`old${slot}`" v-model="oldKey" v-model:valid="oldValid" :key-no="slot" :label="`Current value of key ${slot}`" id-prefix="ck-old" />
      <p v-if="slot !== 0" class="help -mt-2">Keys 1–4 are changed as (new ⊕ old) with a CRC, so the current value is required.</p>
      <KeyRefPicker
        v-model="masterKey"
        v-model:valid="masterValid"
        :key-no="0"
        label="Key 0 (to authenticate)"
        :none-label="hasKey0Session ? 'Current session' : null"
        id-prefix="ck-master"
      />
      <p v-if="slot === 0" class="banner banner-warn text-xs">
        <TriangleAlert :size="14" class="mt-0.5 shrink-0 text-warn" />
        Key 0 is the master key. If the new value is lost, file settings, keys and configuration can never be changed again.
      </p>
    </div>

    <!-- Step 2: backup -->
    <div v-else-if="step === 'backup'" class="space-y-4">
      <div class="rounded-lg border border-line p-4">
        <p class="font-semibold">Save first, then change</p>
        <ol class="mt-2 list-decimal space-y-1 pl-5 text-muted">
          <li>The new key is written to the vault <span class="font-medium text-fg">first</span>, with status <span class="chip chip-warn h-5">pending</span>.</li>
          <li>ChangeKey is sent to the tag.</li>
          <li>The app authenticates with the new key to prove it works, then marks it <span class="chip chip-ok h-5">active</span> and the old one <span class="chip chip-neutral h-5">retired</span>.</li>
          <li>On any failure the pending entry stays, so the key is never lost.</li>
        </ol>
      </div>
      <div v-if="vaultUnlocked" class="banner banner-ok">
        <LockOpen :size="16" class="mt-0.5 shrink-0 text-ok" />
        <div>
          <p class="font-medium">The vault is unlocked.</p>
          <p class="text-muted">The key will be stored for UID <span class="mono">{{ tagUid ?? 'read with GetCardUID' }}</span> in <span class="mono">{{ app.vault?.path }}</span>.</p>
        </div>
      </div>
      <template v-else>
        <div class="banner banner-danger">
          <Lock :size="16" class="mt-0.5 shrink-0 text-danger" />
          <div>
            <p class="font-medium">The vault is locked: the new key cannot be backed up.</p>
            <p class="text-muted">Unlock the vault, or continue without a backup by typing the phrase below.</p>
            <button class="btn btn-sm mt-2" type="button" @click="emit('close'); goTo('vault')">Open the vault</button>
          </div>
        </div>
        <div v-if="source === 'random'" class="space-y-2 rounded-lg border border-warn/40 p-3">
          <p class="font-medium">Generated key: copy it now, it will not be shown again</p>
          <div class="flex items-center gap-1">
            <span class="hex flex-1 rounded bg-surface-2 px-2 py-1.5">{{ generated ? (showGenerated ? generated : '•'.repeat(32)) : 'Generating…' }}</span>
            <button type="button" class="btn btn-ghost btn-sm btn-icon" :aria-label="showGenerated ? 'Hide key' : 'Show key'" @click="showGenerated = !showGenerated">
              <EyeOff v-if="showGenerated" :size="14" /><Eye v-else :size="14" />
            </button>
            <CopyButton v-if="generated" :value="generated" label="Copy key" />
          </div>
          <label class="flex items-center gap-2 text-xs"><input v-model="generatedStored" type="checkbox" class="checkbox" /> I have stored this key somewhere safe.</label>
        </div>
        <div>
          <label class="label" for="ck-nobackup">Type <span class="mono font-semibold text-danger">{{ CONFIRM.noBackup }}</span> to continue without a backup</label>
          <input id="ck-nobackup" v-model="noBackup" class="input mono" autocomplete="off" spellcheck="false" />
        </div>
      </template>
    </div>

    <!-- Step 3: review -->
    <div v-else-if="step === 'review'" class="space-y-4">
      <dl class="dl rounded-lg border border-line p-4">
        <dt>Slot</dt>
        <dd class="font-semibold">Key {{ slot }}</dd>
        <dt>New key</dt>
        <dd>{{ source === 'hex' ? 'Typed hex key' : vaultUnlocked ? 'Random (generated by the backend, never shown)' : 'Random (generated above)' }}</dd>
        <dt>New version</dt>
        <dd class="mono">{{ version }} (0x{{ version.toString(16).toUpperCase().padStart(2, '0') }})</dd>
        <template v-if="slot !== 0">
          <dt>Old key</dt>
          <dd>{{ keySourceLabel(oldKey, '—') }}</dd>
        </template>
        <dt>Authenticate with</dt>
        <dd>{{ keySourceLabel(masterKey, 'Current session (key 0)') }}</dd>
        <dt>Backup</dt>
        <dd :class="vaultUnlocked ? 'text-ok' : 'text-danger'">{{ vaultUnlocked ? 'Saved to the vault first, as pending' : 'None (NO BACKUP)' }}</dd>
        <template v-if="note.trim()">
          <dt>Note</dt>
          <dd>{{ note }}</dd>
        </template>
      </dl>
      <p class="text-muted">
        After ChangeKey the current session ends{{ slot === 0 ? '' : ' (the app re-authenticates with the new key to verify it)' }}.
        <template v-if="slot === 0"> Changing key 0 ends the session immediately; the app re-authenticates with the new key 0 to verify it.</template>
      </p>
    </div>

    <!-- Step 4: result -->
    <div v-else class="space-y-4">
      <template v-if="result">
        <div class="flex items-center gap-3 rounded-xl border px-4 py-3" :class="result.verified ? 'border-ok/40 bg-ok-soft text-ok' : 'border-warn/40 bg-warn-soft text-warn'">
          <CircleCheck v-if="result.verified" :size="24" />
          <TriangleAlert v-else :size="24" />
          <div>
            <p class="font-semibold">{{ result.verified ? 'Key changed and verified' : 'Key sent, not verified' }}</p>
            <p class="text-xs text-fg/80">{{ result.message }}</p>
          </div>
        </div>
        <dl class="dl">
          <dt>UID</dt>
          <dd class="mono">{{ result.uid }}</dd>
          <dt>Key / version</dt>
          <dd>Key {{ result.keyNo }} · version {{ result.newKeyVersion }}</dd>
          <dt>Vault</dt>
          <dd :class="result.savedToVault ? 'text-ok' : 'text-danger'">{{ result.savedToVault ? (result.verified ? 'Saved, now active' : 'Saved as pending') : 'Not saved' }}</dd>
        </dl>
      </template>
      <template v-else-if="error">
        <div class="flex items-start gap-3 rounded-xl border border-danger/40 bg-danger-soft px-4 py-3">
          <CircleX :size="22" class="shrink-0 text-danger" />
          <div>
            <p class="font-semibold text-danger">Key change failed</p>
            <p class="mt-0.5">{{ error.message }}</p>
            <p v-if="error.sw !== null" class="mono mt-1 text-xs">SW {{ error.sw.toString(16).toUpperCase().padStart(4, '0') }}</p>
          </div>
        </div>
        <p class="text-muted">
          If the vault was unlocked, the new key is kept there as <span class="chip chip-warn h-5">pending</span>. Check the Vault view before retrying:
          the tag may or may not have accepted the new key.
        </p>
      </template>
    </div>

    <template #footer>
      <template v-if="step === 'key'">
        <button class="btn" @click="emit('close')">Cancel</button>
        <button class="btn btn-primary" :disabled="!keyStepOk" @click="toBackup">Next</button>
      </template>
      <template v-else-if="step === 'backup'">
        <button class="btn" @click="step = 'key'">Back</button>
        <button class="btn btn-primary" :disabled="!backupOk" @click="step = 'review'">Next</button>
      </template>
      <template v-else-if="step === 'review'">
        <button class="btn" :disabled="busy" @click="step = 'backup'">Back</button>
        <button class="btn btn-danger" :disabled="busy" @click="submit">
          <LoaderCircle v-if="busy" :size="14" class="spin" /> Change key {{ slot }}
        </button>
      </template>
      <template v-else>
        <button v-if="result?.savedToVault || error" class="btn" @click="emit('close'); goTo('vault')">Open vault</button>
        <button class="btn btn-primary" @click="emit('close')">Done</button>
      </template>
    </template>
  </Modal>
</template>
