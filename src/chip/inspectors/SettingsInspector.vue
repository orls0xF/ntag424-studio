<script setup lang="ts">
// Configuration inspector (SetConfiguration), in two zones.
//   INFO     Random ID, LRP, failed-auth counter: state when known
//   ACTIONS  Random ID on, LRP on (both irreversible: exact phrase from api.ts
//            CONFIRM, checked again by the backend), failed-auth counter (an
//            editable value; a risky limit asks for CONFIRM.keyLockout).
// Every change needs Key 0 unlocked. The logic lives in ../chipConfig.ts.
import { computed, ref } from 'vue';
import { Binary, Fingerprint } from '@lucide/vue';
import { CONFIRM } from '../../lib/api';
import { toast } from '../../state/toasts';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import Explain from '../../components/Explain.vue';
import { activeKey, present } from '../chipState';
import { FAILED_CTR_FACTORY, configFacts, enableLrp, failedCtrRisky, setFailedCtr, setRandomId, type ConfigResult, type FailedCtr } from '../chipConfig';
import ActionButton from '../ActionButton.vue';
import PanelZones from '../panel/PanelZones.vue';

type Pill = { text: string; tone: '' | 'vbadge-ok' | 'vbadge-warn' };

const rid = computed<Pill>(() => {
  const f = configFacts.value.randomId;
  if (f.state === 'unknown') return { text: present.value ? '…' : '–', tone: '' };
  return f.state === 'on' ? { text: configFacts.value.randomIdPending ? 'on · next select' : 'on', tone: 'vbadge-warn' } : { text: 'off', tone: '' };
});
const lrp = computed<Pill>(() => {
  const f = configFacts.value.lrp;
  if (!present.value) return { text: '–', tone: '' };
  if (f.state === 'on') return { text: 'on', tone: 'vbadge-warn' };
  if (f.state === 'off') return { text: 'off', tone: '' };
  return { text: 'unknown', tone: '' };
});
const ctr = computed<Pill>(() => {
  const c = configFacts.value.failedCtr;
  if (!present.value) return { text: '–', tone: '' };
  if (!c) return { text: 'unknown', tone: '' };
  return c.enabled ? { text: `${c.limit} / −${c.decrement}`, tone: 'vbadge-ok' } : { text: 'off', tone: '' };
});

const masterUnlocked = computed(() => activeKey.value === 0);

// ---- Random ID
const ridOpen = ref(false);
const ridBusy = ref(false);
const ridError = ref<string | null>(null);
async function confirmRandomId(phrase: string | null) {
  if (!phrase) return;
  ridBusy.value = true;
  ridError.value = null;
  const r = await setRandomId(phrase);
  ridBusy.value = false;
  done(r, ridError, ridOpen, 'Random ID on', 'From the next select');
}

// ---- LRP
const lrpOpen = ref(false);
const lrpBusy = ref(false);
const lrpError = ref<string | null>(null);
async function confirmLrp(phrase: string | null) {
  if (!phrase) return;
  lrpBusy.value = true;
  lrpError.value = null;
  const r = await enableLrp(phrase);
  lrpBusy.value = false;
  done(r, lrpError, lrpOpen, 'LRP mode on', '');
}

// ---- Failed-try counter
const ctrForm = ref(false);
const ctrEnabled = ref(true);
const ctrLimit = ref(FAILED_CTR_FACTORY.limit);
const ctrDecr = ref(FAILED_CTR_FACTORY.decrement);
const ctrOpen = ref(false);
const ctrBusy = ref(false);
const ctrError = ref<string | null>(null);
const ctrValue = computed<FailedCtr>(() => ({ enabled: ctrEnabled.value, limit: ctrLimit.value, decrement: ctrDecr.value }));
const ctrInvalid = computed<string | null>(() => {
  if (!ctrEnabled.value) return null;
  if (!Number.isInteger(ctrLimit.value) || ctrLimit.value < 1 || ctrLimit.value > 65535) return 'Limit: 1–65535';
  if (!Number.isInteger(ctrDecr.value) || ctrDecr.value < 0 || ctrDecr.value > 65535) return 'Decrement: 0–65535';
  return null;
});
const ctrRisky = computed(() => !ctrInvalid.value && failedCtrRisky(ctrValue.value));
function openCtrForm() {
  const c = configFacts.value.failedCtr ?? FAILED_CTR_FACTORY;
  ctrEnabled.value = c.enabled;
  ctrLimit.value = c.enabled ? c.limit : FAILED_CTR_FACTORY.limit;
  ctrDecr.value = c.enabled ? c.decrement : FAILED_CTR_FACTORY.decrement;
  ctrForm.value = !ctrForm.value;
}
function factoryValues() {
  ctrEnabled.value = FAILED_CTR_FACTORY.enabled;
  ctrLimit.value = FAILED_CTR_FACTORY.limit;
  ctrDecr.value = FAILED_CTR_FACTORY.decrement;
}
function askCtr() {
  if (ctrInvalid.value) return;
  ctrError.value = null;
  ctrOpen.value = true;
}
async function confirmCtr(phrase: string | null) {
  if (ctrInvalid.value) return;
  ctrBusy.value = true;
  ctrError.value = null;
  const r = await setFailedCtr({ ...ctrValue.value }, phrase);
  ctrBusy.value = false;
  done(r, ctrError, ctrOpen, 'Failed-auth counter set', '');
  if (r.ok) ctrForm.value = false;
}

function done(r: ConfigResult, err: { value: string | null }, open: { value: boolean }, title: string, text: string) {
  if (r.ok) {
    open.value = false;
    toast('ok', title, text);
  } else {
    err.value = r.message;
  }
}
</script>

<template>
  <PanelZones>
    <template #info>
      <dl class="info-dl">
        <dt><Explain term="random UID">Random ID</Explain></dt>
        <dd><span class="vbadge" :class="rid.tone">{{ rid.text }}</span></dd>
        <dt><Explain term="LRP">LRP</Explain></dt>
        <dd><span class="vbadge" :class="lrp.tone">{{ lrp.text }}</span></dd>
        <dt>Failed-auth ctr</dt>
        <dd>
          <span class="vbadge" :class="ctr.tone" title="Limit / decrement per success">{{ ctr.text }}</span>
          <span v-if="!configFacts.failedCtr && present" class="text-[11.5px] text-subtle">factory {{ FAILED_CTR_FACTORY.limit }} / −{{ FAILED_CTR_FACTORY.decrement }}</span>
        </dd>
      </dl>
      <p v-if="configFacts.lrp.state === 'on'" class="mt-3 text-[12px] text-warn">LRP: this app cannot authenticate</p>
    </template>

    <template #actions>
      <form v-if="ctrForm && masterUnlocked" class="ctr-form" @submit.prevent="askCtr">
        <div class="flex items-center gap-2">
          <p class="act-title m-0! flex-1">Failed-auth counter</p>
          <label class="flex items-center gap-1.5 text-[12px]"><input v-model="ctrEnabled" type="checkbox" class="checkbox" /> On</label>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <div>
            <label class="label" for="ctr-limit">Limit</label>
            <input id="ctr-limit" v-model.number="ctrLimit" type="number" min="1" max="65535" class="input mono" :disabled="!ctrEnabled" />
          </div>
          <div>
            <label class="label" for="ctr-decr">Decrement</label>
            <input id="ctr-decr" v-model.number="ctrDecr" type="number" min="0" max="65535" class="input mono" :disabled="!ctrEnabled" />
          </div>
        </div>
        <p v-if="ctrInvalid" class="field-error">{{ ctrInvalid }}</p>
        <p v-else-if="ctrRisky" class="text-[12px] text-danger">Key 0 can be blocked for good.</p>
        <div class="flex items-center gap-2">
          <button type="button" class="btn btn-ghost btn-sm" @click="factoryValues">Factory</button>
          <div class="flex-1" />
          <button type="button" class="btn btn-sm" @click="ctrForm = false">Cancel</button>
          <button type="submit" class="btn btn-danger btn-sm" :disabled="!!ctrInvalid">Apply…</button>
        </div>
      </form>
      <div v-else class="act-grid">
        <ActionButton
          label="Random ID on"
          :icon="Fingerprint"
          :needs="0"
          danger
          :disabled-reason="configFacts.randomId.state === 'on' ? 'Already on' : null"
          trace-id="settings:change"
          @click="ridError = null; ridOpen = true"
        />
        <ActionButton
          label="LRP on"
          :icon="Binary"
          :needs="0"
          danger
          :disabled-reason="configFacts.lrp.state === 'on' ? 'Already on' : null"
          @click="lrpError = null; lrpOpen = true"
        />
        <ActionButton class="wide" label="Failed-auth counter" edit :needs="0" @click="openCtrForm" />
      </div>
    </template>
  </PanelZones>

  <ConfirmDialog
    :open="ridOpen"
    title="Random ID on"
    confirm-label="Turn on"
    :phrase="CONFIRM.randomId"
    irreversible
    warning="Irreversible. UID and originality check then need a key."
    :busy="ridBusy"
    @close="ridOpen = false"
    @confirm="confirmRandomId"
  >
    <p v-if="ridError" class="text-danger">{{ ridError }}</p>
  </ConfirmDialog>

  <ConfirmDialog
    :open="lrpOpen"
    title="LRP on"
    confirm-label="Turn on"
    :phrase="CONFIRM.lrp"
    irreversible
    warning="Irreversible. This app cannot authenticate with LRP."
    :busy="lrpBusy"
    @close="lrpOpen = false"
    @confirm="confirmLrp"
  >
    <p v-if="lrpError" class="text-danger">{{ lrpError }}</p>
  </ConfirmDialog>

  <ConfirmDialog
    :open="ctrOpen"
    title="Failed-auth counter"
    :confirm-label="ctrRisky ? 'Set anyway' : 'Set'"
    :phrase="ctrRisky ? CONFIRM.keyLockout : null"
    :busy="ctrBusy"
    @close="ctrOpen = false"
    @confirm="confirmCtr"
  >
    <p v-if="ctrEnabled">Limit <span class="font-semibold">{{ ctrLimit }}</span> · decrement <span class="font-semibold">{{ ctrDecr }}</span></p>
    <p v-else>Off</p>
    <p v-if="ctrRisky" class="mt-3 font-medium text-danger">Key 0 can be blocked for good.</p>
    <p v-if="ctrError" class="mt-3 text-danger">{{ ctrError }}</p>
  </ConfirmDialog>
</template>

<style scoped>
.ctr-form {
  display: grid;
  gap: 8px;
}
</style>
