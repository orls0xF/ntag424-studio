<script setup lang="ts">
// Tap counter inspector: what the tap counter is, its current value (read from
// the tag with GetFileCounters when the rules allow it, otherwise the tap
// number of the last link checked on this computer), where it appears in the
// link, and why that lets a website spot a copied link.
import { computed, ref } from 'vue';
import { RefreshCw, SearchCheck, ShieldCheck } from '@lucide/vue';
import { FREE, NEVER } from '../../lib/fileSettings';
import { app, openTask, tagUid } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { lastAccepted } from '../../views/tasks/read-write-check/checkLink';
import { fileViews, present, readTapCounter, summary } from '../chipState';
import { accessInk, isKeyNo, keyInk, keyShort } from '../keys';
import ActionButton from '../ActionButton.vue';
import Odometer from '../Odometer.vue';
import Section from './Section.vue';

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
/** Where the count appears in the link: hidden in p= (made with a key), in plain text, or not at all. */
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
    readNote.value = v === null ? (summary.counterNote ?? 'No count returned') : null;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div>
    <Section title="Count">
      <div class="meter">
        <Odometer :value="mode === 'on' ? shown.value : null" />
        <div class="min-w-0 text-[12px]">
          <template v-if="mode === 'absent'"><p class="text-muted">No tag</p></template>
          <template v-else-if="mode === 'loading'"><p class="text-muted">Reading…</p></template>
          <template v-else-if="mode === 'off'">
            <p class="font-semibold">Off</p>
            <p class="text-muted">Needs a <Explain term="secure link">secure link</Explain></p>
          </template>
          <template v-else-if="shown.source === 'tag'">
            <p class="font-semibold">{{ shown.value === 1 ? '1 tap' : `${shown.value} taps` }}</p>
            <p v-if="typeof summary.counterWith === 'number'" class="text-muted">Read with {{ keyShort(summary.counterWith) }}</p>
          </template>
          <template v-else-if="shown.source === 'link'">
            <p class="font-semibold">At least {{ shown.value }}</p>
            <p class="text-muted">Last checked link</p>
          </template>
          <template v-else>
            <p class="font-semibold">Unknown</p>
            <p v-if="ctrRet === NEVER" class="text-muted">Only inside a tap's link</p>
            <p v-else class="text-muted">Reading…</p>
          </template>
        </div>
      </div>

      <div class="mt-3 space-y-2">
        <template v-if="mode === 'off'">
          <ActionButton
            label="Set up a secure link"
            :icon="ShieldCheck"
            :needs="link2.rights.change"
            :asks-for-key="true"
            @click="openTask('secure-link')"
          />
        </template>
        <template v-else>
          <ActionButton
            v-if="ctrRet !== NEVER"
            label="Read tap counter"
            description="Not counted as a tap"
            :icon="RefreshCw"
            :needs="ctrRet"
            :busy="busy"
            :disabled-reason="mode === 'on' ? null : 'Reading rules…'"
            trace-id="counter:read"
            @click="readNow"
          />
          <p v-if="readNote" class="text-[12px] text-danger">{{ readNote }}</p>
        </template>
        <ActionButton label="Check a link" description="Offline, no tag needed" :icon="SearchCheck" :needs-tag="false" @click="openTask('check-link')" />
      </div>
    </Section>

    <Section v-if="mode === 'on' && sdm" title="Details">
      <dl class="facts">
        <dt>In the link</dt>
        <dd>
          <template v-if="inLink.kind === 'hidden'">
            Encrypted in <span class="mono font-semibold">p=</span>,
            <span class="font-semibold" :style="{ color: keyInk(inLink.key) }">{{ keyShort(inLink.key) }}</span>
          </template>
          <template v-else-if="inLink.kind === 'plain'">Plain text</template>
          <template v-else>No</template>
        </dd>
        <dt>Signed by</dt>
        <dd>
          <template v-if="signKey !== null">
            <span class="mono font-semibold">c=</span>,
            <span class="font-semibold" :style="{ color: keyInk(signKey) }">{{ keyShort(signKey) }}</span>
          </template>
          <template v-else>None</template>
        </dd>
        <dt>Read (GetFileCounters)</dt>
        <dd>
          <span v-if="ctrRet !== null" class="font-semibold" :style="{ color: accessInk(ctrRet) }">{{ ctrRet === NEVER ? 'Never' : ctrRet === FREE ? 'Anyone' : keyShort(ctrRet) }}</span>
        </dd>
        <template v-if="sdm.readCtrLimitEnabled && sdm.readCtrLimit !== null">
          <dt>Limit</dt>
          <dd>{{ sdm.readCtrLimit }} taps</dd>
        </template>
      </dl>
      <p v-if="!summary.link.dynamic && summary.link.status !== 'unknown'" class="mt-2 text-[12px] text-warn">Link is plain: count not in it.</p>
      <p class="mt-2 text-[11.5px] text-subtle">Link reads by this app count as taps.</p>
    </Section>

  </div>
</template>

<style scoped>
.meter {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 12px;
  border-radius: 12px;
  border: 1px solid var(--region-border);
  background: var(--drawer-inset);
}
.facts {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 14px;
  font-size: 12.5px;
}
.facts dt {
  color: var(--c-muted);
}
.steps {
  display: grid;
  gap: 10px;
  font-size: 12.5px;
}
.steps li {
  display: flex;
  gap: 10px;
  align-items: flex-start;
}
.steps .n {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  flex-shrink: 0;
  border-radius: 7px;
  color: var(--c-accent);
  background: var(--c-accent-soft);
}
.example {
  padding: 10px 12px;
  border-radius: 10px;
  border: 1px dashed var(--region-border-hover);
}
.num {
  padding: 0 6px;
  border-radius: 6px;
  font: 600 11.5px/18px var(--font-mono);
  color: var(--c-fg);
  background: var(--c-surface-3);
}
</style>
