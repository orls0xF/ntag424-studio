<script setup lang="ts">
// Keys: the five application keys with version, vault status, usage in the
// file settings, an authentication test, and the change-key wizard.
import { computed, ref, watch } from 'vue';
import { CircleCheck, CircleX, CreditCard, KeyRound, LoaderCircle, RefreshCw, Replace, ShieldQuestion } from '@lucide/vue';
import * as api from '../lib/api';
import type { KeyRef } from '../lib/types';
import { FREE, NEVER } from '../lib/fileSettings';
import { app, cardReady, loadFileSettings, refreshVault, run, tagUid, tagVaultEntry } from '../state/app';
import { toast } from '../state/toasts';
import EmptyState from '../components/EmptyState.vue';
import KeyRefPicker from '../components/KeyRefPicker.vue';
import Modal from '../components/Modal.vue';
import PageHeader from '../components/PageHeader.vue';
import ChangeKeyWizard from './keys/ChangeKeyWizard.vue';

const ROLE: Record<number, string> = {
  0: 'Application master key. Required for ChangeKey, ChangeFileSettings (by default) and SetConfiguration.',
  1: 'Application key. Free for your own use, e.g. SDM MetaRead.',
  2: 'Application key. Factory read key of file 03; often SDM FileRead.',
  3: 'Application key. Factory write key of file 03.',
  4: 'Application key. Free for your own use.',
};

const versions = ref<(number | null)[]>([null, null, null, null, null]);
const loadingVersion = ref<number | null>(null);
async function readVersion(n: number) {
  loadingVersion.value = n;
  try {
    const v = await run(() => api.keyGetVersion(n), { context: `GetKeyVersion ${n}` });
    if (v !== undefined) versions.value[n] = v;
  } finally {
    loadingVersion.value = null;
  }
}
const readingAll = ref(false);
async function readAll() {
  readingAll.value = true;
  try {
    for (let n = 0; n < 5; n++) await readVersion(n);
    for (const f of [1, 2, 3]) if (!app.fileSettings[f]) await loadFileSettings(f, true);
  } finally {
    readingAll.value = false;
  }
}

/** Where each key is referenced by the loaded file settings. */
const usage = computed(() => {
  const out: string[][] = [[], [], [], [], []];
  for (const fs of Object.values(app.fileSettings)) {
    const f = `File 0${fs.fileNo}`;
    const add = (c: number, what: string) => {
      if (c >= 0 && c <= 4) out[c].push(`${f} ${what}`);
    };
    add(fs.access.read, 'Read');
    add(fs.access.write, 'Write');
    add(fs.access.readWrite, 'R&W');
    add(fs.access.change, 'Change');
    if (fs.sdm) {
      add(fs.sdm.metaRead, 'SDM MetaRead');
      add(fs.sdm.fileRead, 'SDM FileRead');
      add(fs.sdm.ctrRet, 'SDM CtrRet');
    }
  }
  return out;
});

function vaultInfo(n: number) {
  const keys = tagVaultEntry.value?.keys.filter((k) => k.keyNo === n) ?? [];
  return {
    active: keys.find((k) => k.status === 'active') ?? null,
    pending: keys.filter((k) => k.status === 'pending').length,
  };
}

// ---- Auth test
const testOpen = ref(false);
const testSlot = ref(0);
const testKey = ref<KeyRef | null>({ kind: 'default' });
const testValid = ref(true);
const testing = ref(false);
const testResults = ref<({ ok: boolean; at: string } | null)[]>([null, null, null, null, null]);
function openTest(n: number) {
  testSlot.value = n;
  testOpen.value = true;
}
async function runTest() {
  if (!testKey.value || !testValid.value) return;
  testing.value = true;
  try {
    const key = testKey.value;
    const slot = testSlot.value;
    const s = await run(() => api.auth(slot, key), { context: `Auth test key ${slot}` });
    testResults.value[slot] = { ok: !!s, at: new Date().toLocaleTimeString('en-GB') };
    if (s) {
      testOpen.value = false;
      await promoteIfProven(slot, key);
    }
  } finally {
    testing.value = false;
  }
}

/**
 * A vault record that is not active (e.g. the pending key of a failed key
 * change) just authenticated on this tag, so it is the key on the tag: mark
 * it active in the vault.
 */
async function promoteIfProven(slot: number, key: KeyRef) {
  if (key.kind !== 'vault' || !key.id || key.uid !== tagUid.value) return;
  const rec = app.vaultEntries.find((e) => e.uid === key.uid)?.keys.find((k) => k.id === key.id && k.keyNo === slot);
  if (!rec || rec.status === 'active') return;
  const id = key.id;
  const entry = await run(() => api.vaultSetKeyStatus(key.uid, slot, id, 'active'), { context: 'Vault', noSessionSync: true });
  if (entry) {
    toast('ok', `Key ${slot} marked active in the vault`, `The ${rec.status} record authenticated on this tag, so it is the key the tag holds.`);
    await refreshVault();
  }
}

// This view is kept alive: drop results that belong to a previous tag.
watch(
  () => app.cardGeneration,
  () => {
    versions.value = [null, null, null, null, null];
    testResults.value = [null, null, null, null, null];
  },
);

// ---- Change key
const wizardOpen = ref(false);
const wizardSlot = ref(0);
function openWizard(n: number) {
  wizardSlot.value = n;
  wizardOpen.value = true;
}
function onChanged(r: { keyNo: number; newKeyVersion: number; verified: boolean }) {
  versions.value[r.keyNo] = r.newKeyVersion;
  testResults.value[r.keyNo] = r.verified ? { ok: true, at: new Date().toLocaleTimeString('en-GB') } : null;
}
</script>

<template>
  <div>
    <PageHeader title="Keys" subtitle="Five AES-128 application keys. Changing a key always saves it to the vault first.">
      <button class="btn" :disabled="!cardReady || readingAll" @click="readAll">
        <RefreshCw :size="14" :class="readingAll ? 'spin' : ''" /> Read all versions
      </button>
      <button class="btn btn-primary" :disabled="!cardReady" @click="openWizard(0)"><Replace :size="14" /> Change key…</button>
    </PageHeader>

    <EmptyState v-if="!cardReady" :icon="CreditCard" title="No tag on the reader" text="Place an NTAG 424 DNA on the reader to inspect its keys." />

    <div v-else class="grid grid-cols-1 gap-4 lg:grid-cols-2 2xl:grid-cols-3">
      <section v-for="n in 5" :key="n" class="card flex flex-col">
        <div class="card-header">
          <h2 class="card-title"><KeyRound :size="15" /> Key {{ n - 1 }}</h2>
          <span v-if="app.session?.keyNo === n - 1" class="chip chip-ok">Session</span>
        </div>
        <div class="card-body flex flex-1 flex-col gap-3">
          <p class="text-xs text-muted">{{ ROLE[n - 1] }}</p>
          <dl class="dl">
            <dt>Version</dt>
            <dd class="flex items-center gap-2">
              <span class="mono font-semibold">{{ versions[n - 1] === null ? '—' : '0x' + versions[n - 1]!.toString(16).toUpperCase().padStart(2, '0') }}</span>
              <button class="btn btn-ghost btn-sm" :disabled="loadingVersion === n - 1" @click="readVersion(n - 1)">
                <LoaderCircle v-if="loadingVersion === n - 1" :size="12" class="spin" /> Read
              </button>
            </dd>
            <dt>Vault</dt>
            <dd>
              <template v-if="!app.vault?.unlocked"><span class="text-subtle">locked</span></template>
              <template v-else-if="vaultInfo(n - 1).active">
                <span class="chip chip-ok">active v{{ vaultInfo(n - 1).active!.version }}</span>
              </template>
              <span v-else class="chip chip-neutral">not stored</span>
              <span v-if="vaultInfo(n - 1).pending" class="chip chip-warn ml-1">{{ vaultInfo(n - 1).pending }} pending</span>
            </dd>
            <dt>Auth test</dt>
            <dd>
              <span v-if="testResults[n - 1]?.ok" class="inline-flex items-center gap-1 text-ok"><CircleCheck :size="14" /> passed {{ testResults[n - 1]!.at }}</span>
              <span v-else-if="testResults[n - 1]" class="inline-flex items-center gap-1 text-danger"><CircleX :size="14" /> failed {{ testResults[n - 1]!.at }}</span>
              <span v-else class="text-subtle">not run</span>
            </dd>
          </dl>
          <div v-if="usage[n - 1].length" class="flex flex-wrap gap-1">
            <span v-for="u in usage[n - 1]" :key="u" class="chip chip-neutral h-5 text-[11px]">{{ u }}</span>
          </div>
          <div class="mt-auto flex gap-2 pt-1">
            <button class="btn btn-sm" @click="openTest(n - 1)"><ShieldQuestion :size="13" /> Test auth</button>
            <button class="btn btn-sm" @click="openWizard(n - 1)"><Replace :size="13" /> Change…</button>
          </div>
        </div>
      </section>
      <section class="card card-body flex flex-col justify-center gap-2 text-xs text-muted">
        <p class="text-[13px] font-semibold text-fg">Access conditions</p>
        <p><span class="chip chip-accent h-5">Key N</span> needs a session with that key.</p>
        <p><span class="chip chip-ok h-5">Free {{ FREE.toString(16).toUpperCase() }}</span> no authentication.</p>
        <p><span class="chip chip-danger h-5">Never {{ NEVER.toString(16).toUpperCase() }}</span> not allowed, ever.</p>
        <p>Key usage chips reflect file settings read in this card session.</p>
      </section>
    </div>

    <Modal :open="testOpen" :title="`Test authentication with key ${testSlot}`" subtitle="Runs AuthenticateEV2First. On success it becomes the current session." size="sm" :persistent="testing" @close="testOpen = false">
      <form @submit.prevent="runTest">
        <KeyRefPicker :key="testSlot" v-model="testKey" v-model:valid="testValid" :key-no="testSlot" label="Key value" id-prefix="test" />
      </form>
      <template #footer>
        <button class="btn" :disabled="testing" @click="testOpen = false">Cancel</button>
        <button class="btn btn-primary" :disabled="!testValid || !testKey || testing" @click="runTest">
          <LoaderCircle v-if="testing" :size="14" class="spin" /> Test
        </button>
      </template>
    </Modal>

    <ChangeKeyWizard :open="wizardOpen" :initial-slot="wizardSlot" :current-versions="versions" @close="wizardOpen = false" @done="onChanged" />
  </div>
</template>
