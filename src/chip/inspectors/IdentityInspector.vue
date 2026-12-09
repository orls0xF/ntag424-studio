<script setup lang="ts">
// Identity inspector, in two zones.
//   INFO     UID (fixed / Random ID), product, GetVersion fields, originality
//            signature result
//   ACTIONS  Copy UID, Check signature (NXP originality), Read real UID (Random ID,
//            any key), Tag summary
import { computed, ref } from 'vue';
import { BadgeCheck, Copy, Eye, ScanLine } from '@lucide/vue';
import * as api from '../../lib/api';
import { byteHex, spacedHex } from '../../lib/hex';
import { plainError } from '../../lib/plainErrors';
import { app, call, openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { copyText } from '../../lib/clipboard';
import { toast } from '../../state/toasts';
import { activeKey, checkGenuine, holdTag, present, summary } from '../chipState';
import { configFacts } from '../chipConfig';
import ActionButton from '../ActionButton.vue';
import PanelZones from '../panel/PanelZones.vue';

const tag = computed(() => app.tag);
const v = computed(() => tag.value?.version ?? null);
const random = computed(() => configFacts.value.randomId.state === 'on');
/** Serial number hidden by Random ID and not read with a key yet. */
const hidden = computed(() => summary.identified && !summary.uid);

/** Reading the real serial number (GetCardUID) works with any unlocked key; the master key is suggested. */
const anyKey = computed(() => activeKey.value ?? 0);

const uidBusy = ref(false);
const uidError = ref<string | null>(null);
async function readRealUid() {
  uidBusy.value = true;
  uidError.value = null;
  const gen = app.cardGeneration;
  try {
    const uid = await holdTag(() => call(() => api.tagGetCardUid()));
    if (gen === app.cardGeneration) app.realUid = uid;
  } catch (e) {
    uidError.value = plainError(e);
  } finally {
    uidBusy.value = false;
  }
}

const genuine = computed(() => (summary.checkingGenuine ? 'checking' : summary.genuine));
const GENUINE = {
  yes: { text: 'valid · NXP', cls: 'vbadge-ok' },
  no: { text: 'invalid', cls: 'vbadge-danger' },
  checking: { text: 'checking…', cls: '' },
  unknown: { text: 'not checked', cls: '' },
} as const;

async function copyUid() {
  if (summary.uid && (await copyText(summary.uid))) toast('ok', 'UID copied');
}

/** A byte with its plain meaning when known. */
function code(n: number, names: Record<number, string> = {}): string {
  const name = names[n];
  return name ? `${byteHex(n)} · ${name}` : byteHex(n);
}
const VENDOR: Record<number, string> = { 0x04: 'NXP' };
const HW_TYPE: Record<number, string> = { 0x04: 'NTAG' };
const SUBTYPE: Record<number, string> = { 0x02: '50 pF', 0x08: '50 pF, TT' };
const STORAGE: Record<number, string> = { 0x11: '256–512 B' };
const PROTOCOL: Record<number, string> = { 0x05: 'ISO/IEC 14443-2/-3' };
</script>

<template>
  <PanelZones>
    <template #info>
      <dl class="info-dl">
        <dt>UID</dt>
        <dd>
          <span v-if="!present || !summary.identified" class="text-muted">–</span>
          <span v-else-if="summary.uid" class="mono text-[13px] font-semibold">{{ spacedHex(summary.uid) }}</span>
          <span v-else class="text-muted">hidden</span>
          <span v-if="random && !configFacts.randomIdPending" class="vbadge vbadge-warn"><Explain term="random UID">Random ID</Explain></span>
          <span v-if="configFacts.randomIdPending" class="vbadge vbadge-warn">Random ID next select</span>
          <span v-if="random && app.realUid && summary.uid" class="vbadge">real UID</span>
        </dd>
        <dt><Explain term="originality">Originality</Explain></dt>
        <dd>
          <span class="vbadge" :class="GENUINE[genuine].cls">{{ GENUINE[genuine].text }}</span>
          <span v-if="genuine !== 'yes' && genuine !== 'checking' && summary.genuineNote" class="text-[12px] text-muted">{{ summary.genuineNote }}</span>
        </dd>
        <dt>Product</dt>
        <dd>{{ summary.productName ?? 'NTAG 424 DNA' }}</dd>
      </dl>

      <template v-if="v">
        <p class="info-title">GetVersion</p>
        <dl class="info-dl">
          <dt>Vendor</dt>
          <dd>{{ code(v.vendorId, VENDOR) }}</dd>
          <dt>Type</dt>
          <dd>{{ code(v.hwType, HW_TYPE) }} · {{ code(v.hwSubType, SUBTYPE) }}</dd>
          <dt>HW</dt>
          <dd class="font-mono">{{ byteHex(v.hwMajor) }} {{ byteHex(v.hwMinor) }}</dd>
          <dt>SW</dt>
          <dd>
            <span class="font-mono">{{ byteHex(v.swMajor) }} {{ byteHex(v.swMinor) }}</span>
            <template v-if="v.swType !== v.hwType || v.swSubType !== v.hwSubType"> · type {{ byteHex(v.swType) }} · {{ byteHex(v.swSubType) }}</template>
          </dd>
          <dt>Storage</dt>
          <dd>{{ code(v.hwStorageSize, STORAGE) }}</dd>
          <dt>Protocol</dt>
          <dd>{{ code(v.hwProtocol, PROTOCOL) }}</dd>
          <dt>Made</dt>
          <dd>week {{ v.productionWeek }}, {{ v.productionYear }}</dd>
          <dt>Batch</dt>
          <dd class="mono">{{ spacedHex(v.batchNo) }}</dd>
          <dt>Fab key</dt>
          <dd class="mono">{{ byteHex(v.fabKey) }}</dd>
          <dt>ATS</dt>
          <dd class="mono">{{ tag?.ats ? spacedHex(tag.ats) : '–' }}</dd>
        </dl>
      </template>
    </template>

    <template #actions>
      <div class="act-grid">
        <ActionButton
          label="Check signature"
          :class="summary.uidRandom ? 'wide' : ''"
          :icon="BadgeCheck"
          :needs="summary.uidRandom ? anyKey : undefined"
          :busy="summary.checkingGenuine"
          trace-id="identity:genuine"
          @click="checkGenuine()"
        />
        <ActionButton v-if="!hidden" label="Copy UID" :icon="Copy" :disabled-reason="summary.uid ? null : 'UID hidden'" @click="copyUid" />
        <ActionButton v-if="hidden" label="Read real UID" :icon="Eye" :needs="anyKey" :busy="uidBusy" @click="readRealUid" />
        <ActionButton label="Tag summary" :icon="ScanLine" @click="openTask('read')" />
        <p v-if="uidError" class="wide text-[12px] text-danger">{{ uidError }}</p>
      </div>
    </template>
  </PanelZones>
</template>
