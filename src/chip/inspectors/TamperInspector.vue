<script setup lang="ts">
// Tamper loop inspector (NTAG 424 DNA TagTamper, NT4H2421Tx §10), in two zones.
//   INFO     detection on/off, loop now (TTCurrStatus), ever opened (TTPermStatus),
//            who may read it (TTStatusKey, when known), raw bytes
//   ACTIONS  Read loop (GetTTStatus: measures it), Tag Tamper on (SetConfiguration
//            07h, irreversible: CONFIRM.tagTamper, checked again by the backend),
//            Who may read (TTStatusKey). Changes need Key 0 unlocked.
import { computed, ref } from 'vue';
import { RefreshCw, ScanLine } from '@lucide/vue';
import { CONFIRM } from '../../lib/api';
import type { AccessCond, TtState } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { toast } from '../../state/toasts';
import { spacedHex } from '../../lib/hex';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import Explain from '../../components/Explain.vue';
import { present, readTamper, summary } from '../chipState';
import { setTagTamper, ttFacts } from '../chipConfig';
import { accessColor, accessInk, accessLabel } from '../keys';
import ActionButton from '../ActionButton.vue';
import SealIcon from '../SealIcon.vue';
import AccessPicker from '../files/AccessPicker.vue';
import PanelZones from '../panel/PanelZones.vue';

const tt = computed(() => (present.value ? summary.tt : null));
const WORD: Record<TtState, string> = { close: 'closed', open: 'open', invalid: 'off', unknown: '?' };
const pill = (s: TtState | undefined, yesNo = false) => {
  if (!s) return { text: present.value ? '–' : '–', tone: '' };
  if (yesNo && (s === 'open' || s === 'close')) return { text: s === 'open' ? 'yes' : 'no', tone: s === 'open' ? 'vbadge-warn' : 'vbadge-ok' };
  return { text: WORD[s], tone: s === 'open' ? 'vbadge-warn' : s === 'close' ? 'vbadge-ok' : '' };
};
const now = computed(() => pill(tt.value?.curr));
const ever = computed(() => pill(tt.value?.perm, true));
const detection = computed(() => (!present.value ? '–' : ttFacts.value.state === 'unknown' ? 'unknown' : ttFacts.value.state));
const readCond = computed(() => ttFacts.value.readCond);

const busy = ref(false);
async function readNow() {
  busy.value = true;
  try {
    await readTamper();
  } finally {
    busy.value = false;
  }
}

// ---- Tag Tamper on (irreversible), with who may read the loop.
const CHOICES: AccessCond[] = [FREE, 0, 1, 2, 3, 4, NEVER];
const onOpen = ref(false);
const onKey = ref<AccessCond>(FREE);
const onBusy = ref(false);
const onError = ref<string | null>(null);
async function confirmOn(phrase: string | null) {
  if (!phrase) return;
  onBusy.value = true;
  onError.value = null;
  const r = await setTagTamper(true, onKey.value, phrase);
  onBusy.value = false;
  if (r.ok) {
    onOpen.value = false;
    toast('ok', 'Tag Tamper on', '');
    void readTamper();
  } else onError.value = r.message;
}

// ---- Who may read the loop (TTStatusKey, reversible).
const keyForm = ref(false);
const keyValue = ref<AccessCond>(FREE);
const keyBusy = ref(false);
const keyError = ref<string | null>(null);
function openKeyForm() {
  keyValue.value = readCond.value ?? FREE;
  keyError.value = null;
  keyForm.value = !keyForm.value;
}
async function applyKey() {
  keyBusy.value = true;
  keyError.value = null;
  const r = await setTagTamper(false, keyValue.value, null);
  keyBusy.value = false;
  if (r.ok) {
    keyForm.value = false;
    toast('ok', 'Loop read access set', accessLabel(keyValue.value));
  } else keyError.value = r.message;
}
</script>

<template>
  <PanelZones>
    <template #info>
      <dl class="info-dl">
        <dt><Explain term="tag tamper">Detection</Explain></dt>
        <dd><span class="vbadge">{{ detection }}</span></dd>
        <template v-if="detection !== 'off'">
          <dt>Now</dt>
          <dd><span class="vbadge" :class="now.tone">{{ now.text }}</span></dd>
          <dt>Ever opened</dt>
          <dd><span class="vbadge" :class="ever.tone">{{ ever.text }}</span></dd>
        </template>
        <dt>R</dt>
        <dd>
          <span v-if="readCond !== null" class="vbadge" :style="{ '--bc': accessColor(readCond), '--bi': accessInk(readCond) }"><SealIcon v-if="readCond === NEVER" :size="11" />{{ accessLabel(readCond) }}</span>
          <span v-else class="text-subtle">not known</span>
        </dd>
        <template v-if="tt">
          <dt>Raw</dt>
          <dd class="mono">{{ spacedHex(tt.raw) }}</dd>
        </template>
      </dl>
      <p v-if="summary.ttNote" class="mt-2 text-[12px] text-warn">{{ summary.ttNote }}</p>
    </template>

    <template #actions>
      <form v-if="keyForm" class="tt-form" @submit.prevent="applyKey">
        <p class="act-title m-0!">Who may read the loop</p>
        <AccessPicker id="tt-key" v-model="keyValue" :choices="CHOICES" />
        <p v-if="keyError" class="field-error">{{ keyError }}</p>
        <div class="flex items-center gap-2">
          <div class="flex-1" />
          <button type="button" class="btn btn-sm" @click="keyForm = false">Cancel</button>
          <button type="submit" class="btn btn-sm btn-primary" :disabled="keyBusy">Apply</button>
        </div>
      </form>
      <div v-else class="act-grid">
        <ActionButton
          label="Read loop"
          :icon="RefreshCw"
          :needs="readCond ?? undefined"
          :busy="busy"
          trace-id="tamper:read"
          @click="readNow"
        />
        <ActionButton
          v-if="ttFacts.state !== 'on'"
          label="Tag Tamper on"
          :icon="ScanLine"
          :needs="0"
          danger
          trace-id="tamper:change"
          @click="onError = null; onKey = readCond ?? FREE; onOpen = true"
        />
        <ActionButton v-else label="Who may read" edit :needs="0" trace-id="tamper:change" @click="openKeyForm" />
      </div>
    </template>
  </PanelZones>

  <ConfirmDialog
    :open="onOpen"
    title="Tag Tamper on"
    confirm-label="Turn on"
    :phrase="CONFIRM.tagTamper"
    irreversible
    warning="Irreversible · detection cannot be turned off"
    :busy="onBusy"
    @close="onOpen = false"
    @confirm="confirmOn"
  >
    <label class="label" for="tt-on-key">Who may read the loop</label>
    <AccessPicker id="tt-on-key" v-model="onKey" :choices="CHOICES" />
    <p v-if="onError" class="mt-3 text-danger">{{ onError }}</p>
  </ConfirmDialog>
</template>

<style scoped>
.tt-form {
  display: grid;
  gap: 8px;
}
</style>
