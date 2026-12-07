<script setup lang="ts">
// Chip settings inspector: Random ID, LRP mode and the failed-try counter,
// each explained in one sentence with its state when known, and the changes in
// a red danger zone. Every change needs the master key (key 0) unlocked; Random
// ID and LRP can never be undone and ask for their exact phrase (api.ts
// CONFIRM, checked again by the backend). A risky failed-try limit asks for
// CONFIRM.keyLockout. The logic lives in ../chipConfig.ts.
import { computed, ref } from 'vue';
import { Binary, Fingerprint, ShieldAlert, Shuffle, SlidersHorizontal, TriangleAlert } from '@lucide/vue';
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
  return f.state === 'on' ? { text: 'On, forever', tone: 'warn' } : { text: 'Off', tone: 'off' };
});
const lrp = computed<Pill>(() => {
  const f = configFacts.value.lrp;
  if (!present.value) return { text: '–', tone: 'unknown' };
  if (f.state === 'on') return { text: 'On, forever', tone: 'warn' };
  if (f.state === 'off') return { text: 'Off', tone: 'off' };
  return { text: 'Not known yet', tone: 'unknown' };
});
const ctr = computed<Pill>(() => {
  const c = configFacts.value.failedCtr;
  if (!present.value) return { text: '–', tone: 'unknown' };
  if (!c) return { text: 'Not shown by the tag', tone: 'unknown' };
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
  done(r, ridError, ridOpen, 'Random ID is on', 'From the next tap the tag shows a new made-up serial number every time.');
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
  done(r, lrpError, lrpOpen, 'LRP mode is on', 'This app can no longer unlock keys on this tag.');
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
  if (!Number.isInteger(ctrLimit.value) || ctrLimit.value < 1 || ctrLimit.value > 65535) return 'The limit must be a whole number from 1 to 65535.';
  if (!Number.isInteger(ctrDecr.value) || ctrDecr.value < 0 || ctrDecr.value > 65535) return 'The amount must be a whole number from 0 to 65535.';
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
    <Section title="What is set">
      <ul class="space-y-2.5">
        <li class="setting">
          <span class="ic"><Shuffle :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold"><Explain term="random UID">Random ID</Explain></p>
              <span class="pill" :class="rid.tone">{{ rid.text }}</span>
            </div>
            <p class="mt-0.5 text-[12px] text-muted">When on, the tag shows a new made-up serial number at every tap, so nobody can follow it around.</p>
            <p v-if="configFacts.randomIdPending" class="mt-1 text-[11.5px] text-warn">Turned on from here. It shows from the next time the tag is placed on the reader.</p>
          </div>
        </li>
        <li class="setting">
          <span class="ic"><Binary :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold">
                <Explain title="LRP mode" text="Leakage Resilient Primitive: another way for the chip to encrypt, harder to attack by measuring the chip. Most apps, this one included, only work with the usual AES mode.">LRP mode</Explain>
              </p>
              <span class="pill" :class="lrp.tone">{{ lrp.text }}</span>
            </div>
            <p class="mt-0.5 text-[12px] text-muted">When on, the chip encrypts in a different way, and this app can no longer unlock any of its keys.</p>
            <p v-if="lrp.tone === 'unknown' && present" class="mt-1 text-[11.5px] text-subtle">The tag does not say. It shows as Off once any key is unlocked.</p>
          </div>
        </li>
        <li class="setting">
          <span class="ic"><ShieldAlert :size="15" /></span>
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2">
              <p class="flex-1 text-[13px] font-semibold"><Explain term="wrong try">Failed-try counter</Explain></p>
              <span class="pill" :class="ctr.tone">{{ ctr.text }}</span>
            </div>
            <p class="mt-0.5 text-[12px] text-muted">The tag counts wrong keys and, past a limit, blocks them; a blocked master key can never be unblocked.</p>
            <p v-if="configFacts.failedCtr?.enabled" class="mt-1 text-[11.5px] text-subtle">
              Set from here: blocks after {{ configFacts.failedCtr.limit }} wrong tries, each right key takes {{ configFacts.failedCtr.decrement }} off.
            </p>
            <p v-else-if="!configFacts.failedCtr && present" class="mt-1 text-[11.5px] text-subtle">
              The tag never tells. From the factory: on, limit {{ FAILED_CTR_FACTORY.limit }}, each right key takes {{ FAILED_CTR_FACTORY.decrement }} off.
            </p>
          </div>
        </li>
      </ul>
    </Section>

    <Section title="Danger zone">
      <div class="danger">
        <p class="flex gap-2 text-[12.5px]">
          <TriangleAlert :size="15" class="mt-0.5 shrink-0 text-danger" />
          <span>
            <span class="font-semibold text-danger">Every change here needs the master key.</span>
            <span class="text-muted"> Random ID and LRP mode can never be turned off again.</span>
          </span>
        </p>
        <p v-if="configFacts.lrp.state === 'on'" class="mt-2 text-[12px] text-warn">
          LRP mode is on, so this app can no longer unlock the master key to change anything here.
        </p>
        <div class="mt-3 space-y-2">
          <ActionButton
            label="Turn on Random ID"
            description="Hide the serial number for good."
            :icon="Fingerprint"
            :needs="0"
            danger
            :disabled-reason="configFacts.randomId.state === 'on' ? 'Already on' : null"
            trace-id="settings:change"
            @click="ridError = null; ridOpen = true"
          />
          <ActionButton
            label="Turn on LRP mode"
            description="Switch the encryption for good. This app stops working with the tag."
            :icon="Binary"
            :needs="0"
            danger
            :disabled-reason="configFacts.lrp.state === 'on' ? 'Already on' : null"
            @click="lrpError = null; lrpOpen = true"
          />
          <ActionButton
            label="Set the failed-try limit"
            description="How many wrong keys the tag accepts before it blocks them. Can be changed again."
            :icon="SlidersHorizontal"
            :needs="0"
            danger
            @click="openCtrForm"
          />
        </div>

        <form v-if="ctrForm && masterUnlocked" class="ctr-form" @submit.prevent="askCtr">
          <label class="flex items-center gap-2 text-[12.5px] font-medium">
            <input v-model="ctrEnabled" type="checkbox" class="checkbox" /> Count wrong tries
          </label>
          <div class="grid grid-cols-2 gap-2.5">
            <div>
              <label class="label" for="ctr-limit">Block after</label>
              <input id="ctr-limit" v-model.number="ctrLimit" type="number" min="1" max="65535" class="input mono" :disabled="!ctrEnabled" />
              <p class="help">wrong tries</p>
            </div>
            <div>
              <label class="label" for="ctr-decr">Each right key takes off</label>
              <input id="ctr-decr" v-model.number="ctrDecr" type="number" min="0" max="65535" class="input mono" :disabled="!ctrEnabled" />
              <p class="help">from the count</p>
            </div>
          </div>
          <p v-if="ctrInvalid" class="field-error">{{ ctrInvalid }}</p>
          <p v-else-if="ctrRisky" class="text-[12px] text-danger">
            {{ ctrDecr === 0 ? 'With 0, wrong tries add up for the whole life of the tag.' : 'A limit under 10 can block the master key after a few typos.' }}
            A blocked master key can never be unblocked.
          </p>
          <p v-else-if="!ctrEnabled" class="help mt-0">Off: the tag never blocks a key, however many wrong tries.</p>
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
      title="Turn on Random ID forever?"
      confirm-label="Turn on Random ID forever"
      :phrase="CONFIRM.randomId"
      irreversible
      :busy="ridBusy"
      @close="ridOpen = false"
      @confirm="confirmRandomId"
    >
      <p>From the next tap, the tag shows a new made-up serial number every time.</p>
      <ul class="mt-3 list-disc space-y-1 pl-5 text-muted">
        <li>
          The real serial number<template v-if="summary.uid"> <span class="mono text-fg">{{ summary.uid }}</span></template> can then be read only with a key.
        </li>
        <li>Checking that the chip is genuine will need a key too.</li>
        <li>Systems that recognise tags by their serial number will stop recognising this one.</li>
        <li>Secure links keep working.</li>
      </ul>
      <p v-if="ridError" class="mt-3 text-danger">{{ ridError }}</p>
    </ConfirmDialog>

    <ConfirmDialog
      :open="lrpOpen"
      title="Turn on LRP mode forever?"
      confirm-label="Turn on LRP forever"
      :phrase="CONFIRM.lrp"
      irreversible
      :busy="lrpBusy"
      @close="lrpOpen = false"
      @confirm="confirmLrp"
    >
      <p>The chip switches for good to a different kind of encryption (LRP).</p>
      <ul class="mt-3 list-disc space-y-1 pl-5 text-muted">
        <li>This app can never unlock any key on this tag again, so you cannot change its link, files or keys from here.</li>
        <li>Secure links are then made in a different way: websites that check them today will refuse them.</li>
        <li>Phones can still read the link.</li>
      </ul>
      <p v-if="lrpError" class="mt-3 text-danger">{{ lrpError }}</p>
    </ConfirmDialog>

    <ConfirmDialog
      :open="ctrOpen"
      title="Set the failed-try counter?"
      :confirm-label="ctrRisky ? 'Set it anyway' : 'Set it'"
      :phrase="ctrRisky ? CONFIRM.keyLockout : null"
      :busy="ctrBusy"
      @close="ctrOpen = false"
      @confirm="confirmCtr"
    >
      <p v-if="ctrEnabled">
        The tag will block a key after <span class="font-semibold">{{ ctrLimit }}</span> wrong tries. Each time a key is accepted,
        <span class="font-semibold">{{ ctrDecr }}</span> is taken off the count.
      </p>
      <p v-else>The tag will stop counting wrong tries and never block a key.</p>
      <p class="mt-2 text-muted">You can change this again later, with the master key.</p>
      <p v-if="ctrRisky" class="mt-3 font-medium text-danger">
        With these values a few wrong tries with the master key (a typo, an old saved key) can block it for good. Without the master key, no key, file
        rule or setting can ever be changed again.
      </p>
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
