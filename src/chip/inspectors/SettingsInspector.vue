<script setup lang="ts">
// Chip settings inspector: Random ID, LRP mode and the failed-try counter,
// each explained in one sentence with its state when known, and the changes in
// a red danger zone. Every change needs the master key (key 0) unlocked; Random
// ID and LRP can never be undone and ask for their exact phrase (api.ts
// CONFIRM, checked again by the backend). A risky failed-try limit asks for
// CONFIRM.keyLockout. The logic lives in ../chipConfig.ts.
import { computed, ref } from 'vue';
import { Binary, Fingerprint, ShieldAlert, Shuffle, SlidersHorizontal } from '@lucide/vue';
import { CONFIRM } from '../../lib/api';
import { toast } from '../../state/toasts';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import Explain from '../../components/Explain.vue';
import { activeKey, present, summary } from '../chipState';
import { FAILED_CTR_FACTORY, configFacts, enableLrp, failedCtrRisky, setFailedCtr, setRandomId, type ConfigResult, type FailedCtr } from '../chipConfig';
import ActionButton from '../ActionButton.vue';
import Section from './Section.vue';

type Pill = { text: string; tone: 'on' | 'off' | 'unknown' | 'warn' };

const rid = computed<Pill>(() => {
  const f = configFacts.value.randomId;
  if (f.state === 'unknown') return { text: present.value ? 'Reading…' : '–', tone: 'unknown' };
  return f.state === 'on' ? { text: 'On', tone: 'warn' } : { text: 'Off', tone: 'off' };
});
const lrp = computed<Pill>(() => {
  const f = configFacts.value.lrp;
  if (!present.value) return { text: '–', tone: 'unknown' };
  if (f.state === 'on') return { text: 'On', tone: 'warn' };
  if (f.state === 'off') return { text: 'Off', tone: 'off' };
  return { text: 'Unknown', tone: 'unknown' };
});
const ctr = computed<Pill>(() => {
  const c = configFacts.value.failedCtr;
  if (!present.value) return { text: '–', tone: 'unknown' };
  if (!c) return { text: 'Not readable', tone: 'unknown' };
  return c.enabled ? { text: `Limit ${c.limit}`, tone: 'on' } : { text: 'Off', tone: 'off' };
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
  done(r, ridError, ridOpen, 'Random ID on', 'Active from the next tap.');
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
  if (!Number.isInteger(ctrLimit.value) || ctrLimit.value < 1 || ctrLimit.value > 65535) return 'Limit: 1 to 65535';
  if (!Number.isInteger(ctrDecr.value) || ctrDecr.value < 0 || ctrDecr.value > 65535) return 'Decrement: 0 to 65535';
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
  done(r, ctrError, ctrOpen, 'Failed-try counter set', '');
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
  <div>
    <Section title="Current">
      <ul class="space-y-2.5">
        <li class="setting">
          <span class="ic"><Shuffle :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold"><Explain term="random UID">Random ID</Explain></p>
              <span class="pill" :class="rid.tone">{{ rid.text }}</span>
            </div>
            <p v-if="configFacts.randomIdPending" class="mt-1 text-[11.5px] text-warn">Active from the next tap</p>
          </div>
        </li>
        <li class="setting">
          <span class="ic"><Binary :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold">
                <Explain title="LRP mode" text="Leakage Resilient Primitive crypto. Not supported by this app.">LRP mode</Explain>
              </p>
              <span class="pill" :class="lrp.tone">{{ lrp.text }}</span>
            </div>
            <p v-if="lrp.tone === 'unknown' && present" class="mt-1 text-[11.5px] text-subtle">Known after any unlock</p>
          </div>
        </li>
        <li class="setting">
          <span class="ic"><ShieldAlert :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold">Failed-try counter</p>
              <span class="pill" :class="ctr.tone">{{ ctr.text }}</span>
            </div>
            <p v-if="configFacts.failedCtr?.enabled" class="mt-1 text-[11.5px] text-subtle">
              Set here: limit {{ configFacts.failedCtr.limit }}, decrement {{ configFacts.failedCtr.decrement }}
            </p>
            <p v-else-if="!configFacts.failedCtr && present" class="mt-1 text-[11.5px] text-subtle">
              Factory: limit {{ FAILED_CTR_FACTORY.limit }}, decrement {{ FAILED_CTR_FACTORY.decrement }}
            </p>
          </div>
        </li>
      </ul>
    </Section>

    <Section title="Danger zone">
      <div class="danger">
        <p v-if="configFacts.lrp.state === 'on'" class="mb-3 text-[12px] text-warn">LRP on: this app cannot unlock keys.</p>
        <div class="space-y-2">
          <ActionButton
            label="Turn on Random ID"
            description="Irreversible"
            :icon="Fingerprint"
            :needs="0"
            danger
            :disabled-reason="configFacts.randomId.state === 'on' ? 'Already on' : null"
            trace-id="settings:change"
            @click="ridError = null; ridOpen = true"
          />
          <ActionButton
            label="Turn on LRP mode"
            description="Irreversible. Unsupported by this app."
            :icon="Binary"
            :needs="0"
            danger
            :disabled-reason="configFacts.lrp.state === 'on' ? 'Already on' : null"
            @click="lrpError = null; lrpOpen = true"
          />
          <ActionButton
            label="Set failed-try limit"
            description="Reversible"
            :icon="SlidersHorizontal"
            :needs="0"
            danger
            @click="openCtrForm"
          />
        </div>

        <form v-if="ctrForm && masterUnlocked" class="ctr-form" @submit.prevent="askCtr">
          <label class="flex items-center gap-2 text-[12.5px] font-medium">
            <input v-model="ctrEnabled" type="checkbox" class="checkbox" /> Enabled
          </label>
          <div class="grid grid-cols-2 gap-2.5">
            <div>
              <label class="label" for="ctr-limit">Limit</label>
              <input id="ctr-limit" v-model.number="ctrLimit" type="number" min="1" max="65535" class="input mono" :disabled="!ctrEnabled" />
            </div>
            <div>
              <label class="label" for="ctr-decr">Decrement per success</label>
              <input id="ctr-decr" v-model.number="ctrDecr" type="number" min="0" max="65535" class="input mono" :disabled="!ctrEnabled" />
            </div>
          </div>
          <p v-if="ctrInvalid" class="field-error">{{ ctrInvalid }}</p>
          <p v-else-if="ctrRisky" class="text-[12px] text-danger">
            {{ ctrDecr === 0 ? 'Decrement 0: failures never expire.' : 'Limit under 10.' }} A blocked Key 0 is permanent.
          </p>
          <p v-else-if="!ctrEnabled" class="help mt-0">Off: keys are never blocked.</p>
          <div class="flex items-center gap-2">
            <button type="button" class="btn btn-ghost btn-sm" @click="factoryValues">Factory values</button>
            <div class="flex-1" />
            <button type="button" class="btn btn-sm" @click="ctrForm = false">Cancel</button>
            <button type="submit" class="btn btn-danger btn-sm" :disabled="!!ctrInvalid">Apply…</button>
          </div>
        </form>
      </div>
    </Section>

    <ConfirmDialog
      :open="ridOpen"
      title="Turn on Random ID"
      confirm-label="Turn on Random ID"
      :phrase="CONFIRM.randomId"
      irreversible
      :busy="ridBusy"
      @close="ridOpen = false"
      @confirm="confirmRandomId"
    >
      <ul class="list-disc space-y-1 pl-5 text-muted">
        <li>Real UID<template v-if="summary.uid"> <span class="mono text-fg">{{ summary.uid }}</span></template>: key only</li>
        <li>Originality check: key only</li>
        <li>UID-based systems stop recognising it</li>
        <li>Secure links keep working</li>
      </ul>
      <p v-if="ridError" class="mt-3 text-danger">{{ ridError }}</p>
    </ConfirmDialog>

    <ConfirmDialog
      :open="lrpOpen"
      title="Turn on LRP mode"
      confirm-label="Turn on LRP"
      :phrase="CONFIRM.lrp"
      irreversible
      :busy="lrpBusy"
      @close="lrpOpen = false"
      @confirm="confirmLrp"
    >
      <ul class="list-disc space-y-1 pl-5 text-muted">
        <li>This app can no longer unlock any key</li>
        <li>Secure links change format: current verifiers refuse them</li>
        <li>Phones still read the link</li>
      </ul>
      <p v-if="lrpError" class="mt-3 text-danger">{{ lrpError }}</p>
    </ConfirmDialog>

    <ConfirmDialog
      :open="ctrOpen"
      title="Set failed-try counter"
      :confirm-label="ctrRisky ? 'Set anyway' : 'Set'"
      :phrase="ctrRisky ? CONFIRM.keyLockout : null"
      :busy="ctrBusy"
      @close="ctrOpen = false"
      @confirm="confirmCtr"
    >
      <p v-if="ctrEnabled">Limit <span class="font-semibold">{{ ctrLimit }}</span>, decrement <span class="font-semibold">{{ ctrDecr }}</span>.</p>
      <p v-else>Counter off.</p>
      <p v-if="ctrRisky" class="mt-3 font-medium text-danger">A blocked Key 0 is permanent: nothing can be changed again.</p>
      <p v-if="ctrError" class="mt-3 text-danger">{{ ctrError }}</p>
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.setting {
  display: flex;
  gap: 10px;
  align-items: flex-start;
}
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  flex-shrink: 0;
  border-radius: 8px;
  color: var(--c-muted);
  background: var(--c-surface-3);
}
.pill {
  flex-shrink: 0;
  padding: 1px 8px;
  border-radius: 99px;
  font-size: 11px;
  font-weight: 650;
  white-space: nowrap;
  border: 1px solid var(--c-border);
}
.pill.off {
  color: var(--c-fg);
  background: var(--c-surface-2);
}
.pill.on {
  color: var(--c-ok);
  border-color: color-mix(in srgb, var(--c-ok) 35%, transparent);
  background: var(--c-ok-soft);
}
.pill.warn {
  color: var(--c-warn);
  border-color: color-mix(in srgb, var(--c-warn) 35%, transparent);
  background: var(--c-warn-soft);
}
.pill.unknown {
  color: var(--c-subtle);
  border-style: dashed;
}
.danger {
  padding: 12px;
  border-radius: 12px;
  border: 1px solid color-mix(in srgb, var(--c-danger) 40%, transparent);
  background: linear-gradient(180deg, var(--c-danger-soft), transparent 140px);
}
.ctr-form {
  display: grid;
  gap: 10px;
  margin-top: 10px;
  padding: 12px;
  border-radius: 10px;
  border: 1px solid var(--c-border);
  background: var(--c-surface);
}
</style>
