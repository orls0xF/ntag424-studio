<script setup lang="ts">
// Configuration: failed-authentication counter (reversible) and the
// irreversible Random ID and LRP switches in a "Danger zone".
import { computed, ref } from 'vue';
import { CreditCard, Fingerprint, ShieldAlert, Shuffle, TriangleAlert } from '@lucide/vue';
import * as api from '../lib/api';
import { CONFIRM } from '../lib/api';
import { app, cardReady, loadTag, run } from '../state/app';
import ConfirmDialog from '../components/ConfirmDialog.vue';
import EmptyState from '../components/EmptyState.vue';
import PageHeader from '../components/PageHeader.vue';
import SessionGate from '../components/SessionGate.vue';

// ---- Failed-auth counter
const fcEnabled = ref(true);
const fcLimit = ref(1000);
const fcDecr = ref(10);
const fcConfirm = ref(false);
const fcBusy = ref(false);
// When disabled, the tag ignores limit and decrement (the backend sends the factory values).
const fcError = (): string | null => {
  if (!fcEnabled.value) return null;
  if (!Number.isInteger(fcLimit.value) || fcLimit.value < 1 || fcLimit.value > 65535) return 'The limit must be a whole number from 1 to 65535.';
  if (!Number.isInteger(fcDecr.value) || fcDecr.value < 0 || fcDecr.value > 65535) return 'The decrement must be a whole number from 0 to 65535.';
  return null;
};
/** Same rule as the backend: a low limit or no decrement can block key 0 for good. */
const fcRisky = computed(() => fcEnabled.value && !fcError() && (fcLimit.value < 10 || fcDecr.value === 0));
async function applyFailedCtr(phrase: string | null) {
  fcBusy.value = true;
  try {
    const ok = await run(
      async () => {
        await api.configFailedCtr(fcEnabled.value, fcLimit.value, fcDecr.value, fcRisky.value ? phrase : null);
        return true;
      },
      { context: 'SetConfiguration', success: 'Failed-auth counter configured' },
    );
    if (ok) fcConfirm.value = false;
  } finally {
    fcBusy.value = false;
  }
}

// ---- Danger zone
const ridOpen = ref(false);
const lrpOpen = ref(false);
const dangerBusy = ref(false);
async function enableRandomId(phrase: string | null) {
  if (!phrase) return;
  dangerBusy.value = true;
  try {
    const ok = await run(
      async () => {
        await api.configSetRandomId(phrase);
        return true;
      },
      { context: 'Random ID', success: 'Random ID enabled' },
    );
    if (ok) {
      ridOpen.value = false;
      await loadTag();
    }
  } finally {
    dangerBusy.value = false;
  }
}
async function enableLrp(phrase: string | null) {
  if (!phrase) return;
  dangerBusy.value = true;
  try {
    const ok = await run(
      async () => {
        await api.configEnableLrp(phrase);
        return true;
      },
      { context: 'LRP', success: 'LRP mode enabled' },
    );
    if (ok) lrpOpen.value = false;
  } finally {
    dangerBusy.value = false;
  }
}
</script>

<template>
  <div>
    <PageHeader title="Configuration" subtitle="PICC-level settings sent with SetConfiguration (5C) in Full mode. Every change here needs a session with key 0." />

    <EmptyState v-if="!cardReady" :icon="CreditCard" title="No tag on the reader" text="Place an NTAG 424 DNA on the reader to change its configuration." />

    <div v-else class="space-y-4">
      <SessionGate :key-no="0" what="SetConfiguration" />

      <section class="card">
        <div class="card-header">
          <h2 class="card-title"><ShieldAlert :size="15" /> Failed-authentication counter</h2>
          <span class="chip chip-neutral">Option 0A · reversible</span>
        </div>
        <div class="card-body space-y-4">
          <p class="text-muted">
            Every failed authentication increments TotFailCtr; every successful one decrements it by the decrement value. When it reaches the
            limit, the key involved can no longer be used. A blocked key 1–4 is recovered by changing it with key 0;
            <span class="font-medium text-fg">a blocked key 0 can never be recovered.</span> Factory default: enabled, limit 1000, decrement 10.
          </p>
          <div class="grid grid-cols-3 items-end gap-3">
            <label class="flex h-8 items-center gap-2"><input v-model="fcEnabled" type="checkbox" class="checkbox" /> Enabled</label>
            <div>
              <label class="label" for="fc-limit">TotFailCtrLimit</label>
              <input id="fc-limit" v-model.number="fcLimit" type="number" min="1" max="65535" class="input mono" :disabled="!fcEnabled" />
            </div>
            <div>
              <label class="label" for="fc-decr">TotFailCtrDecr</label>
              <input id="fc-decr" v-model.number="fcDecr" type="number" min="0" max="65535" class="input mono" :disabled="!fcEnabled" />
            </div>
          </div>
          <p v-if="fcError()" class="field-error">{{ fcError() }}</p>
          <p v-if="fcRisky" class="text-xs text-danger">
            {{ fcDecr === 0 ? 'With decrement 0 failures add up for the life of the tag' : 'A limit below 10 can block key 0 after a few typos' }}:
            a blocked key 0 can never be recovered. Applying requires typing {{ CONFIRM.keyLockout }}.
          </p>
          <p v-if="!fcEnabled" class="help mt-0">When disabled, the tag ignores the limit and the decrement.</p>
          <div class="flex justify-end">
            <button class="btn btn-primary" :disabled="!!fcError() || app.session?.keyNo !== 0" @click="fcConfirm = true">Apply…</button>
          </div>
        </div>
      </section>

      <section class="danger-card">
        <div class="flex items-center gap-2 border-b border-danger/30 px-4 py-3">
          <TriangleAlert :size="16" class="text-danger" />
          <h2 class="text-[13px] font-semibold text-danger">Danger zone</h2>
          <span class="text-xs text-muted">Irreversible. These settings can never be turned off again.</span>
        </div>
        <div class="divide-y divide-danger/20">
          <div class="flex items-start justify-between gap-6 px-4 py-4">
            <div class="flex gap-3">
              <Shuffle :size="18" class="mt-0.5 shrink-0 text-danger" />
              <div>
                <p class="font-semibold">Enable Random ID</p>
                <p class="mt-1 max-w-2xl text-muted">
                  The tag answers anticollision with a random 4-byte UID that changes at every activation. The real 7-byte UID is only available with
                  GetCardUID after authentication, and Read_Sig needs authentication too. SUN mirroring of the encrypted UID keeps working.
                  Readers, phones and systems that identify tags by UID will stop recognising it.
                </p>
              </div>
            </div>
            <button class="btn btn-danger shrink-0" :disabled="app.session?.keyNo !== 0 || !!app.tag?.randomIdLikely" @click="ridOpen = true">
              {{ app.tag?.randomIdLikely ? 'Already enabled' : 'Enable Random ID…' }}
            </button>
          </div>
          <div class="flex items-start justify-between gap-6 px-4 py-4">
            <div class="flex gap-3">
              <Fingerprint :size="18" class="mt-0.5 shrink-0 text-danger" />
              <div>
                <p class="font-semibold">Enable LRP mode</p>
                <p class="mt-1 max-w-2xl text-muted">
                  Switches authentication and secure messaging from AES to Leakage Resilient Primitive. AES authentication (EV2First with AES) stops
                  working for good; SUN messages are then computed with LRP. This app only speaks AES, so after this it can no longer authenticate to the tag.
                </p>
              </div>
            </div>
            <button class="btn btn-danger shrink-0" :disabled="app.session?.keyNo !== 0" @click="lrpOpen = true">Enable LRP…</button>
          </div>
        </div>
      </section>
    </div>

    <ConfirmDialog
      :open="fcConfirm"
      title="Configure failed-auth counter"
      :confirm-label="fcRisky ? 'Apply anyway' : 'Apply'"
      :phrase="fcRisky ? CONFIRM.keyLockout : null"
      :busy="fcBusy"
      @close="fcConfirm = false"
      @confirm="applyFailedCtr"
    >
      <p>SetConfiguration option 0A will be sent with:</p>
      <dl class="dl mt-3">
        <dt>FailedCtrOption</dt>
        <dd>{{ fcEnabled ? 'Enabled' : 'Disabled' }}</dd>
        <template v-if="fcEnabled">
          <dt>TotFailCtrLimit</dt>
          <dd class="mono">{{ fcLimit }}</dd>
          <dt>TotFailCtrDecr</dt>
          <dd class="mono">{{ fcDecr }}</dd>
        </template>
      </dl>
      <p v-if="fcRisky" class="mt-3 font-medium text-danger">
        With this configuration a few failed authentications with key 0 (a wrong key, a stale vault entry, a typo) block it permanently. Without
        key 0 no key, file setting or configuration can ever be changed again.
      </p>
    </ConfirmDialog>

    <ConfirmDialog
      :open="ridOpen"
      title="Enable Random ID"
      confirm-label="Enable Random ID forever"
      :phrase="CONFIRM.randomId"
      irreversible
      :busy="dangerBusy"
      @close="ridOpen = false"
      @confirm="enableRandomId"
    >
      <p>SetConfiguration option 00 with PICCConfig bit 1 (UseRID) set will be sent to the tag.</p>
      <ul class="mt-3 list-disc space-y-1 pl-5 text-muted">
        <li>The anticollision UID becomes random at every tap; it is never fixed again.</li>
        <li>The real UID <span class="mono">{{ app.tag?.version.uid ?? '' }}</span> is readable only after authentication (GetCardUID).</li>
        <li>The originality signature can only be read after authentication.</li>
      </ul>
    </ConfirmDialog>

    <ConfirmDialog
      :open="lrpOpen"
      title="Enable LRP mode"
      confirm-label="Enable LRP forever"
      :phrase="CONFIRM.lrp"
      irreversible
      :busy="dangerBusy"
      @close="lrpOpen = false"
      @confirm="enableLrp"
    >
      <p>SetConfiguration option 05 with PDCap2.1 bit 1 (LRP) set will be sent to the tag.</p>
      <ul class="mt-3 list-disc space-y-1 pl-5 text-muted">
        <li>AES authentication is disabled permanently; only LRP authentication works afterwards.</li>
        <li>SUN/SDM MACs and encryption switch to LRP; existing verifiers using AES will reject every link.</li>
        <li>NTAG 424 Studio cannot authenticate to an LRP tag: you will lose all write access from this app.</li>
      </ul>
    </ConfirmDialog>
  </div>
</template>
