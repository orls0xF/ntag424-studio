<script setup lang="ts">
// Configuration inspector (SetConfiguration), in two zones.
//   INFO     Random ID, crypto mode (AES / LRP), failed-auth counter: state when known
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
import { activeKey, present, summary } from '../chipState';
import { FAILED_CTR_FACTORY, configFacts, enableLrp, failedCtrRisky, setFailedCtr, setOption, setRandomId, type ConfigResult, type FailedCtr } from '../chipConfig';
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
  if (f.state === 'on') return { text: 'LRP', tone: '' };
  if (f.state === 'off') return { text: 'AES', tone: '' };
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
  const min = ctrEnabled.value ? 1 : 0;
  if (!Number.isInteger(ctrLimit.value) || ctrLimit.value < min || ctrLimit.value > 65535) return `Limit: ${min}–65535`;
  if (!Number.isInteger(ctrDecr.value) || ctrDecr.value < 0 || ctrDecr.value > 65535) return 'Decrement: 0–65535';
  return null;
});
const ctrRisky = computed(() => !ctrInvalid.value && failedCtrRisky(ctrValue.value));
function openCtrForm() {
  const c = configFacts.value.failedCtr ?? FAILED_CTR_FACTORY;
  ctrEnabled.value = c.enabled;
  ctrLimit.value = c.limit;
  ctrDecr.value = c.decrement;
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

// ---- Any option (raw): option byte + data; 05 composes PDCap2 with 2.5 / 2.6.
const OPTIONS = computed(() => [
  { v: 0x00, label: '00 · PICC config' },
  { v: 0x04, label: '04 · Secure messaging config' },
  { v: 0x05, label: '05 · Capabilities (PDCap2)' },
  ...(summary.tagTamper ? [{ v: 0x07, label: '07 · Tag Tamper (TTConfig, TTStatusKey)' }] : []),
  { v: 0x0a, label: '0A · Failed-auth counter' },
  { v: 0x0b, label: '0B · HW config' },
]);
const optForm = ref(false);
const optText = ref('05');
const optData = ref('');
const pd5 = ref('00');
const pd6 = ref('00');
const optOpen = ref(false);
const optBusy = ref(false);
const optError = ref<string | null>(null);
const optByte = computed(() => (/^[0-9a-fA-F]{1,2}$/.test(optText.value.trim()) ? parseInt(optText.value.trim(), 16) : null));
const isHexByte = (s: string) => /^[0-9a-fA-F]{2}$/.test(s.trim());
const optHex = computed(() => {
  if (optByte.value === 0x05) {
    if (!isHexByte(pd5.value) || !isHexByte(pd6.value)) return null;
    return `00000000${configFacts.value.lrp.state === 'on' ? '02' : '00'}000000${pd5.value.trim()}${pd6.value.trim()}`.toUpperCase();
  }
  const d = optData.value.replace(/\s+/g, '');
  return d && /^([0-9a-fA-F]{2})+$/.test(d) ? d.toUpperCase() : null;
});
const optInvalid = computed(() => (optByte.value === null ? 'Option: one hex byte' : optHex.value === null ? 'Data: hex bytes' : null));
const optPhrase = computed<string | null>(() => {
  const d = optHex.value ?? '';
  const b = (i: number) => parseInt(d.slice(i * 2, i * 2 + 2) || '0', 16);
  if (optByte.value === 0x00 && b(0) & 0x02) return CONFIRM.randomId;
  if (optByte.value === 0x04 && b(0) & 0x04) return CONFIRM.chainedWriteOff;
  if (optByte.value === 0x07 && b(0) & 0x01) return CONFIRM.tagTamper;
  if (optByte.value === 0x05 && b(4) & 0x02 && configFacts.value.lrp.state !== 'on') return CONFIRM.lrp;
  if (optByte.value === 0x0a && d.length === 10 && failedCtrRisky({ enabled: !!(b(0) & 1), limit: b(1) | (b(2) << 8), decrement: b(3) | (b(4) << 8) })) return CONFIRM.keyLockout;
  return null;
});
function askOpt() {
  if (optInvalid.value) return;
  optError.value = null;
  optOpen.value = true;
}
async function confirmOpt(phrase: string | null) {
  if (optInvalid.value || optByte.value === null || !optHex.value) return;
  optBusy.value = true;
  optError.value = null;
  const r = await setOption(optByte.value, optHex.value, phrase);
  optBusy.value = false;
  done(r, optError, optOpen, `Option ${optText.value.toUpperCase()} set`, '');
  if (r.ok) optForm.value = false;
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
        <dt><Explain term="LRP">Crypto mode</Explain></dt>
        <dd><span class="vbadge" :class="lrp.tone">{{ lrp.text }}</span></dd>
        <dt>Failed-auth counter</dt>
        <dd>
          <span class="vbadge" :class="ctr.tone" :title="configFacts.failedCtr?.enabled ? 'Limit / decrement per success' : undefined">{{ ctr.text }}</span>
          <span v-if="!configFacts.failedCtr && present" class="text-[11.5px] text-subtle">factory {{ FAILED_CTR_FACTORY.limit }} / −{{ FAILED_CTR_FACTORY.decrement }}</span>
        </dd>
      </dl>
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
            <input id="ctr-limit" v-model.number="ctrLimit" type="number" min="1" max="65535" class="input mono" />
          </div>
          <div>
            <label class="label" for="ctr-decr">Decrement</label>
            <input id="ctr-decr" v-model.number="ctrDecr" type="number" min="0" max="65535" class="input mono" />
          </div>
        </div>
        <p v-if="ctrInvalid" class="field-error">{{ ctrInvalid }}</p>
        <p v-else-if="ctrRisky" class="text-[12px] text-danger">Key 0 may lock out forever</p>
        <div class="flex items-center gap-2">
          <button type="button" class="btn btn-ghost btn-sm" @click="factoryValues">Factory</button>
          <div class="flex-1" />
          <button type="button" class="btn btn-sm" @click="ctrForm = false">Cancel</button>
          <button type="submit" class="btn btn-sm" :class="ctrRisky ? 'btn-danger' : 'btn-primary'" :disabled="!!ctrInvalid">Apply…</button>
        </div>
      </form>
      <form v-else-if="optForm && masterUnlocked" class="ctr-form" @submit.prevent="askOpt">
        <p class="act-title m-0!">Option (raw)</p>
        <div class="grid grid-cols-[5rem_1fr] gap-2">
          <div>
            <label class="label" for="opt-byte">Option</label>
            <input id="opt-byte" v-model="optText" class="input mono" list="opt-list" autocomplete="off" spellcheck="false" />
            <datalist id="opt-list"><option v-for="o in OPTIONS" :key="o.v" :value="o.v.toString(16).padStart(2, '0').toUpperCase()">{{ o.label }}</option></datalist>
          </div>
          <div v-if="optByte === 5" class="grid grid-cols-2 gap-2">
            <div>
              <label class="label" for="opt-pd5">PDCap2.5</label>
              <input id="opt-pd5" v-model="pd5" class="input mono" maxlength="2" autocomplete="off" />
            </div>
            <div>
              <label class="label" for="opt-pd6">PDCap2.6</label>
              <input id="opt-pd6" v-model="pd6" class="input mono" maxlength="2" autocomplete="off" />
            </div>
          </div>
          <div v-else>
            <label class="label" for="opt-data">Data</label>
            <input id="opt-data" v-model="optData" class="input mono" autocomplete="off" spellcheck="false" />
          </div>
        </div>
        <p v-if="optInvalid" class="field-error">{{ optInvalid }}</p>
        <p v-else class="mono text-[11.5px] break-all text-subtle">{{ optHex }}</p>
        <div class="flex items-center gap-2">
          <div class="flex-1" />
          <button type="button" class="btn btn-sm" @click="optForm = false">Cancel</button>
          <button type="submit" class="btn btn-sm" :class="optPhrase ? 'btn-danger' : 'btn-primary'" :disabled="!!optInvalid">Apply…</button>
        </div>
      </form>
      <div v-else class="act-grid">
        <ActionButton
          v-if="configFacts.randomId.state !== 'on'"
          :class="{ wide: configFacts.lrp.state === 'on' }"
          label="Random ID on"
          :icon="Fingerprint"
          :needs="0"
          danger
          trace-id="settings:change"
          @click="ridError = null; ridOpen = true"
        />
        <ActionButton
          v-if="configFacts.lrp.state !== 'on'"
          :class="{ wide: configFacts.randomId.state === 'on' }"
          label="LRP on"
          :icon="Binary"
          :needs="0"
          danger
          @click="lrpError = null; lrpOpen = true"
        />
        <ActionButton class="wide" label="Failed-auth counter" edit :needs="0" @click="openCtrForm" />
        <ActionButton class="wide" label="Option (raw)" edit :needs="0" @click="optError = null; optForm = true" />
      </div>
    </template>
  </PanelZones>

  <ConfirmDialog
    :open="ridOpen"
    title="Random ID on"
    confirm-label="Turn on"
    :phrase="CONFIRM.randomId"
    irreversible
    warning="Irreversible · UID and originality check need a key"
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
    warning="Irreversible · AES auth off for good"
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
    <p v-if="ctrRisky" class="mt-3 font-medium text-danger">Key 0 may lock out forever</p>
    <p v-if="ctrError" class="mt-3 text-danger">{{ ctrError }}</p>
  </ConfirmDialog>

  <ConfirmDialog
    :open="optOpen"
    :title="`SetConfiguration ${optText.toUpperCase()}`"
    :confirm-label="optPhrase ? 'Set anyway' : 'Set'"
    :phrase="optPhrase"
    :irreversible="optPhrase === CONFIRM.randomId || optPhrase === CONFIRM.lrp || optPhrase === CONFIRM.tagTamper"
    :busy="optBusy"
    @close="optOpen = false"
    @confirm="confirmOpt"
  >
    <p class="font-mono text-[12px] break-all">{{ optHex }}</p>
    <p v-if="optError" class="mt-3 text-danger">{{ optError }}</p>
  </ConfirmDialog>
</template>

<style scoped>
.ctr-form {
  display: grid;
  gap: 8px;
}
</style>
