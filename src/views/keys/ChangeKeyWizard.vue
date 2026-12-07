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
import { call, app, openVault, refreshVault, run, tagUid } from '../../state/app';
import { toast, toastError } from '../../state/toasts';
import Modal from '../../components/Modal.vue';
import KeyRefPicker from '../../components/KeyRefPicker.vue';
import CopyButton from '../../components/CopyButton.vue';

const props = defineProps<{ open: boolean; initialSlot: number; currentVersions: (number | null)[] }>();
const emit = defineEmits<{ close: []; done: [result: ChangeKeyResult] }>();

type Step = 'key' | 'backup' | 'review' | 'result';
const STEPS: { id: Step; label: string }[] = [
  { id: 'key', label: 'New key' },
  { id: 'backup', label: 'Save first' },
  { id: 'review', label: 'Check' },
  { id: 'result', label: 'Done' },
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
const pendingTest = ref<'ok' | 'failed' | null>(null);
const testingPending = ref(false);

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
    pendingTest.value = null;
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
  if (k.kind === 'default') return 'Factory key (all zeros)';
  if (k.kind === 'hex') return 'Key typed in by hand';
  if (k.id) {
    const rec = app.vaultEntries.find((e) => e.uid === k.uid)?.keys.find((x) => x.id === k.id);
    return `Your keys: ${rec?.status === 'pending' ? 'waiting' : rec?.status === 'retired' ? 'old' : 'saved'} Key ${k.keyNo} of tag ${k.uid}${rec ? ` (version ${rec.version})` : ''}`;
  }
  return `Your keys: Key ${k.keyNo} of tag ${k.uid}`;
}

/**
 * The pending vault record of the new key after a failed or unverified change:
 * from the result, or (after an error) the newest pending record of the slot
 * for the tag on the reader.
 */
const pendingRef = computed<{ uid: string; id: string } | null>(() => {
  if (result.value?.pendingKeyId) return { uid: result.value.uid, id: result.value.pendingKeyId };
  const uid = tagUid.value;
  if (!error.value || !uid) return null;
  const rec = app.vaultEntries
    .find((e) => e.uid === uid)
    ?.keys.filter((k) => k.keyNo === slot.value && k.status === 'pending')
    .sort((a, b) => b.createdAt.localeCompare(a.createdAt))[0];
  return rec ? { uid, id: rec.id } : null;
});

/** Authenticates with the pending record; on success it is the key on the tag, so it is marked active. */
async function testPending() {
  const p = pendingRef.value;
  if (!p) return;
  const n = slot.value;
  testingPending.value = true;
  try {
    const s = await run(() => api.auth(n, { kind: 'vault', uid: p.uid, keyNo: n, id: p.id }), { context: `Test pending key ${n}` });
    pendingTest.value = s ? 'ok' : 'failed';
    if (!s) return;
    const entry = await run(() => api.vaultSetKeyStatus(p.uid, n, p.id, 'active'), { context: 'Vault', noSessionSync: true });
    if (entry) toast('ok', `Key ${n} is now marked as in use`, 'The tag accepted the new key, so it holds it.');
    await refreshVault();
  } finally {
    testingPending.value = false;
  }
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
  <Modal :open="open" title="Replace a key" subtitle="Put a new secret key in one of the tag’s five key slots. The master key must be unlocked." size="lg" :persistent="busy" @close="emit('close')">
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
        <span class="label">Which key</span>
        <div class="seg w-full" role="group" aria-label="Which key">
          <button v-for="n in 5" :key="n" type="button" class="flex-1" :aria-pressed="slot === n - 1" @click="slot = n - 1">{{ n === 1 ? 'Master key' : `Key ${n - 1}` }}</button>
        </div>
      </div>
      <div>
        <div class="mb-1 flex items-center justify-between">
          <span class="label mb-0">New key</span>
          <div class="seg" role="group" aria-label="New key source">
            <button type="button" :aria-pressed="source === 'random'" @click="source = 'random'"><Dices :size="12" class="mr-1 inline" />Random</button>
            <button type="button" :aria-pressed="source === 'hex'" @click="source = 'hex'">Type it</button>
          </div>
        </div>
        <p v-if="source === 'random'" class="help mt-0">A new random key made by your computer. Nobody can guess it.</p>
        <div v-else>
          <div class="relative">
            <input v-model="newHex" :type="showNew ? 'text' : 'password'" class="input mono pr-9" :class="{ invalid: !!newHex && !!newHexError }" placeholder="32 characters, 0-9 and A-F" autocomplete="off" spellcheck="false" aria-label="New key" />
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
          <label class="label" for="ck-note">Note (saved in Your keys)</label>
          <input id="ck-note" v-model="note" class="input" placeholder="e.g. shop tags, December" />
        </div>
      </div>
      <KeyRefPicker v-if="slot !== 0" :key="`old${slot}`" v-model="oldKey" v-model:valid="oldValid" :key-no="slot" :label="`The key in slot ${slot} now`" id-prefix="ck-old" />
      <p v-if="slot !== 0" class="help -mt-2">To replace Key 1 to 4 the tag also needs the key it holds now.</p>
      <KeyRefPicker
        v-model="masterKey"
        v-model:valid="masterValid"
        :key-no="0"
        label="Master key (to allow the change)"
        :none-label="hasKey0Session ? 'Already unlocked' : null"
        id-prefix="ck-master"
      />
      <p v-if="slot === 0" class="banner banner-warn text-xs">
        <TriangleAlert :size="14" class="mt-0.5 shrink-0 text-warn" />
        This is the master key. If the new one is lost, nobody can ever change the files’ rules, the keys or the chip settings again.
      </p>
    </div>

    <!-- Step 2: backup -->
    <div v-else-if="step === 'backup'" class="space-y-4">
      <div class="rounded-lg border border-line p-4">
        <p class="font-semibold">Save first, then change</p>
        <ol class="mt-2 list-decimal space-y-1 pl-5 text-muted">
          <li>The new key is saved in Your keys <span class="font-medium text-fg">first</span>, marked <span class="chip chip-warn h-5">waiting</span>.</li>
          <li>Then it is written to the tag.</li>
          <li>The app tries the new key on the tag. If the tag accepts it, it is marked <span class="chip chip-ok h-5">in use</span> and the old one <span class="chip chip-neutral h-5">old</span>.</li>
          <li>If anything goes wrong, the waiting key stays saved, so it is never lost. You can try it later.</li>
        </ol>
      </div>
      <div v-if="vaultUnlocked" class="banner banner-ok">
        <LockOpen :size="16" class="mt-0.5 shrink-0 text-ok" />
        <div>
          <p class="font-medium">Your keys is unlocked.</p>
          <p class="text-muted">The key will be saved for the tag with serial number <span class="mono">{{ tagUid ?? '(read from the tag)' }}</span> in <span class="mono">{{ app.vault?.path }}</span>.</p>
        </div>
      </div>
      <template v-else>
        <div class="banner banner-danger">
          <Lock :size="16" class="mt-0.5 shrink-0 text-danger" />
          <div>
            <p class="font-medium">Your keys is locked, so the new key cannot be saved.</p>
            <p class="text-muted">Unlock Your keys, or go on without saving it by typing the phrase below.</p>
            <button class="btn btn-sm mt-2" type="button" @click="emit('close'); openVault()">Open Your keys</button>
          </div>
        </div>
        <div v-if="source === 'random'" class="space-y-2 rounded-lg border border-warn/40 p-3">
          <p class="font-medium">The new key: copy it now, it will not be shown again</p>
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
          <label class="label" for="ck-nobackup">Type <span class="mono font-semibold text-danger">{{ CONFIRM.noBackup }}</span> to go on without saving the key</label>
          <input id="ck-nobackup" v-model="noBackup" class="input mono" autocomplete="off" spellcheck="false" />
        </div>
      </template>
    </div>

    <!-- Step 3: review -->
    <div v-else-if="step === 'review'" class="space-y-4">
      <dl class="dl rounded-lg border border-line p-4">
        <dt>Key</dt>
        <dd class="font-semibold">Key {{ slot }}</dd>
        <dt>New key</dt>
        <dd>{{ source === 'hex' ? 'Typed in by hand' : vaultUnlocked ? 'Random (made and saved by the app, never shown)' : 'Random (shown on the previous step)' }}</dd>
        <dt>New key version</dt>
        <dd class="mono">{{ version }} (0x{{ version.toString(16).toUpperCase().padStart(2, '0') }})</dd>
        <template v-if="slot !== 0">
          <dt>Key in the slot now</dt>
          <dd>{{ keySourceLabel(oldKey, '—') }}</dd>
        </template>
        <dt>Allowed by</dt>
        <dd>{{ keySourceLabel(masterKey, 'The unlocked master key') }}</dd>
        <dt>Saved in Your keys</dt>
        <dd :class="vaultUnlocked ? 'text-ok' : 'text-danger'">{{ vaultUnlocked ? 'Yes, first, marked waiting' : 'No (NO BACKUP)' }}</dd>
        <template v-if="note.trim()">
          <dt>Note</dt>
          <dd>{{ note }}</dd>
        </template>
      </dl>
      <p class="text-muted">
        After the change the unlocked key is locked again, and the app tries the new key on the tag to check it.
        <template v-if="slot === 0"> To use the master key afterwards, unlock it with the new key from Your keys.</template>
      </p>
    </div>

    <!-- Step 4: result -->
    <div v-else class="space-y-4">
      <template v-if="result">
        <div class="flex items-center gap-3 rounded-xl border px-4 py-3" :class="result.verified ? 'border-ok/40 bg-ok-soft text-ok' : 'border-warn/40 bg-warn-soft text-warn'">
          <CircleCheck v-if="result.verified" :size="24" />
          <TriangleAlert v-else :size="24" />
          <div>
            <p class="font-semibold">{{ result.verified ? 'Key replaced and checked' : 'Key sent, not checked' }}</p>
            <p class="text-xs text-fg/80">{{ result.message }}</p>
          </div>
        </div>
        <dl class="dl">
          <dt>Serial number</dt>
          <dd class="mono">{{ result.uid }}</dd>
          <dt>Key and version</dt>
          <dd>Key {{ result.keyNo }} · version {{ result.newKeyVersion }}</dd>
          <dt>Your keys</dt>
          <dd :class="result.savedToVault ? 'text-ok' : 'text-danger'">
            {{ result.savedToVault ? (result.pendingKeyId ? 'Saved, waiting' : 'Saved, in use') : 'Not saved' }}
          </dd>
        </dl>
        <div v-if="pendingRef" class="space-y-2 rounded-lg border border-warn/40 p-3">
          <p class="text-muted">
            The new key is in Your keys, marked <span class="chip chip-warn h-5">waiting</span>. Try it on the tag: if the tag accepts it, it is marked
            in use. A key the tag refuses counts as a wrong try.
          </p>
          <div class="flex items-center gap-3">
            <button class="btn btn-sm" :disabled="testingPending || !app.reader?.cardPresent" @click="testPending">
              <LoaderCircle v-if="testingPending" :size="13" class="spin" /> Try the waiting key {{ slot }}
            </button>
            <span v-if="pendingTest === 'ok'" class="text-ok">The tag holds the new key.</span>
            <span v-else-if="pendingTest === 'failed'" class="text-danger">The tag refused the waiting key: it probably kept the old one.</span>
          </div>
        </div>
      </template>
      <template v-else-if="error">
        <div class="flex items-start gap-3 rounded-xl border border-danger/40 bg-danger-soft px-4 py-3">
          <CircleX :size="22" class="shrink-0 text-danger" />
          <div>
            <p class="font-semibold text-danger">The key was not replaced</p>
            <p class="mt-0.5">{{ error.message }}</p>
            <p v-if="error.sw !== null" class="mono mt-1 text-xs">Tag answer {{ error.sw.toString(16).toUpperCase().padStart(4, '0') }}</p>
          </div>
        </div>
        <p class="text-muted">
          If Your keys was unlocked, the new key is kept there, marked <span class="chip chip-warn h-5">waiting</span>. The tag may or may not have
          taken it: try the waiting key before you try again. Every saved key can be shown, copied and marked in use in Your keys.
        </p>
        <div v-if="pendingRef" class="flex items-center gap-3">
          <button class="btn btn-sm" :disabled="testingPending || !app.reader?.cardPresent" @click="testPending">
            <LoaderCircle v-if="testingPending" :size="13" class="spin" /> Try the waiting key {{ slot }}
          </button>
          <span v-if="pendingTest === 'ok'" class="text-ok">The tag holds the new key; it is now marked in use.</span>
          <span v-else-if="pendingTest === 'failed'" class="text-danger">The tag refused the waiting key: it probably kept the old one.</span>
        </div>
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
          <LoaderCircle v-if="busy" :size="14" class="spin" /> Replace {{ slot === 0 ? 'the master key' : `Key ${slot}` }}
        </button>
      </template>
      <template v-else>
        <button v-if="result?.savedToVault || error" class="btn" @click="emit('close'); openVault()">Open Your keys</button>
        <button class="btn btn-primary" @click="emit('close')">Done</button>
      </template>
    </template>
  </Modal>
</template>
