<script setup lang="ts">
// SDM read counter inspector, in two zones.
//   INFO     value (GetFileCounters when the access right allows it, otherwise
//            the counter of the last link checked on this computer), where it
//            appears in the NDEF URI (PICC / plain), the MAC key, who may read it (R), limit
//   ACTIONS  Read counter (not counted as a read), Set up SDM (when off), Check link
import { computed, ref } from 'vue';
import { RefreshCw, SearchCheck, ShieldCheck } from '@lucide/vue';
import { FREE, NEVER } from '../../lib/fileSettings';
import { app, openTask, tagUid } from '../../state/app';
import { checkThisLink } from '../../views/tasks/read-write-check/handoff';
import Explain from '../../components/Explain.vue';
import { lastAccepted } from '../../views/tasks/read-write-check/checkLink';
import { fileViews, present, readTapCounter, summary } from '../chipState';
import { accessColor, accessInk, accessLabel, isKeyNo, keyColor, keyInk, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import SealIcon from '../SealIcon.vue';
import PanelZones from '../panel/PanelZones.vue';

const fs = computed(() => summary.files[2].settings);
const sdm = computed(() => (fs.value?.sdmEnabled ? fs.value.sdm : null));
const link2 = computed(() => fileViews.value[2]);

/** How the counter stands on this tag. */
const mode = computed<'absent' | 'loading' | 'off' | 'on'>(() => {
  if (!present.value) return 'absent';
  if (!fs.value) return 'loading';
  return sdm.value ? 'on' : 'off';
});

/** Tap number of the last link from this tag accepted by "Check a link" on this computer (re-read when a dialog closes). */
const lastChecked = computed<number | null>(() => {
  void app.modal;
  const uid = tagUid.value;
  return uid ? lastAccepted(uid) : null;
});

/** Value shown and where it comes from. */
const shown = computed<{ value: number | null; source: 'tag' | 'link' | null }>(() => {
  if (summary.counter !== null) return { value: summary.counter, source: 'tag' };
  if (lastChecked.value !== null) return { value: lastChecked.value, source: 'link' };
  return { value: null, source: null };
});

/** Who may read the count directly (GetFileCounters). */
const ctrRet = computed(() => sdm.value?.ctrRet ?? null);
/** Where the count appears in the link: hidden in PICC (made with a key), in plain text, or not at all. */
const inLink = computed<{ kind: 'hidden'; key: number } | { kind: 'plain' } | { kind: 'none' }>(() => {
  const s = sdm.value;
  if (!s || !s.readCtrMirror) return { kind: 'none' };
  if (isKeyNo(s.metaRead)) return { kind: 'hidden', key: s.metaRead };
  if (s.metaRead === FREE) return { kind: 'plain' };
  return { kind: 'none' };
});
const signKey = computed(() => (sdm.value && isKeyNo(sdm.value.fileRead) ? sdm.value.fileRead : null));

const busy = ref(false);
const readNote = ref<string | null>(null);
async function readNow() {
  busy.value = true;
  readNote.value = null;
  try {
    const v = await readTapCounter();
    readNote.value = v === null ? (summary.counterNote ?? 'No value returned') : null;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <PanelZones>
    <template #info>
      <dl class="info-dl">
        <dt>Value</dt>
        <dd class="tabular-nums">
          <template v-if="mode === 'absent'">–</template>
          <template v-else-if="mode === 'loading'">…</template>
          <template v-else-if="mode === 'off'">–</template>
          <template v-else-if="shown.value !== null">
            <span class="text-[15px] font-semibold">{{ shown.value }}</span>
            <span v-if="shown.source === 'tag' && typeof summary.counterWith === 'number'" class="vbadge" :style="{ '--bc': keyColor(summary.counterWith), '--bi': keyInk(summary.counterWith) }">{{ keyShort(summary.counterWith) }}</span>
            <span v-else-if="shown.source === 'link'" class="vbadge" title="At least: from the last checked link">last check</span>
          </template>
          <template v-else>unknown</template>
        </dd>
        <dt><Explain term="SDM">SDM</Explain></dt>
        <dd>{{ mode === 'on' ? 'on' : mode === 'off' ? 'off' : '–' }}</dd>
        <template v-if="mode === 'on' && sdm">
          <dt>In URI</dt>
          <dd>
            <template v-if="inLink.kind === 'hidden'">
              <span class="mono">PICC</span>
              <span class="vbadge" :style="{ '--bc': keyColor(inLink.key), '--bi': keyInk(inLink.key) }">{{ keyShort(inLink.key) }}</span>
            </template>
            <template v-else-if="inLink.kind === 'plain'">plain</template>
            <template v-else>no</template>
          </dd>
          <dt>MAC</dt>
          <dd>
            <template v-if="signKey !== null">
              <span class="vbadge" :style="{ '--bc': keyColor(signKey), '--bi': keyInk(signKey) }">{{ keyShort(signKey) }}</span>
            </template>
            <template v-else>none</template>
          </dd>
          <dt>R</dt>
          <dd>
            <span v-if="ctrRet !== null" class="vbadge" :style="{ '--bc': accessColor(ctrRet), '--bi': accessInk(ctrRet) }"><SealIcon v-if="ctrRet === NEVER" :size="11" />{{ accessLabel(ctrRet) }}</span>
          </dd>
          <template v-if="sdm.readCtrLimitEnabled && sdm.readCtrLimit !== null">
            <dt>Limit</dt>
            <dd>{{ sdm.readCtrLimit }}</dd>
          </template>
        </template>
      </dl>
      <p v-if="mode === 'on' && !summary.link.dynamic && summary.link.status !== 'unknown'" class="mt-2 text-[12px] text-warn">URI has no SDM codes</p>
    </template>

    <template #actions>
      <div class="act-grid">
        <ActionButton
          v-if="mode === 'off'"
          label="Set up SDM"
          :icon="ShieldCheck"
          :needs="link2.rights.change"
          :asks-for-key="true"
          @click="openTask('secure-link')"
        />
        <ActionButton
          v-else-if="ctrRet !== NEVER"
          label="Read counter"
          :icon="RefreshCw"
          :needs="ctrRet"
          :busy="busy"
          :disabled-reason="mode === 'on' ? null : 'Reading…'"
          trace-id="counter:read"
          @click="readNow"
        />
        <ActionButton label="Check link" :icon="SearchCheck" :needs-tag="false" @click="summary.link.dynamic && summary.link.url ? checkThisLink(summary.link.url) : openTask('check-link')" />
        <p v-if="readNote" class="wide text-[12px] text-danger">{{ readNote }}</p>
      </div>
    </template>
  </PanelZones>
</template>
