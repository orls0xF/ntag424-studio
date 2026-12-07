<script setup lang="ts">
// Tap counter inspector: what the tap counter is, its current value (read from
// the tag with GetFileCounters when the rules allow it, otherwise the tap
// number of the last link checked on this computer), where it appears in the
// link, and why that lets a website spot a copied link.
import { computed, ref } from 'vue';
import { ArrowRight, Copy, Eye, EyeOff, Gauge, RefreshCw, SearchCheck, ShieldCheck } from '@lucide/vue';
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
    readNote.value = v === null ? (summary.counterNote ?? 'The tag did not give the count.') : null;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div>
    <Section title="Count now">
      <div class="meter">
        <Odometer :value="mode === 'on' ? shown.value : null" />
        <div class="min-w-0 text-[12px]">
          <template v-if="mode === 'absent'"><p class="text-muted">No tag on the reader.</p></template>
          <template v-else-if="mode === 'loading'"><p class="text-muted">Reading…</p></template>
          <template v-else-if="mode === 'off'">
            <p class="font-semibold">Off</p>
            <p class="text-muted">It starts counting once the link is a <Explain term="secure link">secure link</Explain>.</p>
          </template>
          <template v-else-if="shown.source === 'tag'">
            <p class="font-semibold">{{ shown.value === 1 ? '1 tap' : `${shown.value} taps` }}</p>
            <p class="text-muted">
              Read from the tag{{ typeof summary.counterWith === 'number' ? ` with ${keyShort(summary.counterWith)}` : '' }}.
            </p>
          </template>
          <template v-else-if="shown.source === 'link'">
            <p class="font-semibold">At least {{ shown.value }}</p>
            <p class="text-muted">From the last link of this tag checked on this computer. The tag may be further on.</p>
          </template>
          <template v-else>
            <p class="font-semibold">Not known yet</p>
            <p v-if="ctrRet !== null && isKeyNo(ctrRet)" class="text-muted">
              Reading it needs <span class="font-semibold" :style="{ color: keyInk(ctrRet) }">{{ keyShort(ctrRet) }}</span>.
            </p>
            <p v-else-if="ctrRet === NEVER" class="text-muted">The tag never tells it directly. Check a link from a tap to see it.</p>
            <p v-else class="text-muted">Reading…</p>
          </template>
        </div>
      </div>

      <div class="mt-3 space-y-2">
        <template v-if="mode === 'off'">
          <ActionButton
            label="Set up a secure link"
            description="A link that changes at every tap, with the count inside."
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
            description="Asks the tag for the count. This does not count as a tap."
            :icon="RefreshCw"
            :needs="ctrRet"
            :busy="busy"
            :disabled-reason="mode === 'on' ? null : 'Reading the rules…'"
            trace-id="counter:read"
            @click="readNow"
          />
          <p v-if="readNote" class="text-[12px] text-danger">{{ readNote }}</p>
        </template>
        <ActionButton label="Check a link" description="Is a link from a tap real, and is it new?" :icon="SearchCheck" :needs-tag="false" @click="openTask('check-link')" />
      </div>
    </Section>

    <Section title="What it is">
      <p class="text-[12.5px] text-muted">
        A number inside the chip that goes up by one every time a phone reads the link. It only goes up, except that setting up a secure link starts it again from zero.
      </p>
      <dl v-if="mode === 'on' && sdm" class="facts mt-3">
        <dt>In the link</dt>
        <dd>
          <template v-if="inLink.kind === 'hidden'">
            Hidden inside <span class="mono font-semibold">p=</span>, locked with
            <span class="font-semibold" :style="{ color: keyInk(inLink.key) }">{{ keyShort(inLink.key) }}</span>
          </template>
          <template v-else-if="inLink.kind === 'plain'">Written in plain sight, anyone can see it</template>
          <template v-else>Not written in the link</template>
        </dd>
        <dt>Signed by</dt>
        <dd>
          <template v-if="signKey !== null">
            <span class="mono font-semibold">c=</span>, made with
            <span class="font-semibold" :style="{ color: keyInk(signKey) }">{{ keyShort(signKey) }}</span>
          </template>
          <template v-else>No signature: a copy cannot be spotted</template>
        </dd>
        <dt>Read directly</dt>
        <dd>
          <span v-if="ctrRet !== null" class="font-semibold" :style="{ color: accessInk(ctrRet) }">{{ ctrRet === NEVER ? 'Never' : ctrRet === FREE ? 'Anyone' : keyShort(ctrRet) }}</span>
        </dd>
        <template v-if="sdm.readCtrLimitEnabled && sdm.readCtrLimit !== null">
          <dt>Limit</dt>
          <dd>The link stops working after {{ sdm.readCtrLimit }} taps</dd>
        </template>
      </dl>
      <p v-if="mode === 'on' && !summary.link.dynamic && summary.link.status !== 'unknown'" class="mt-2 text-[12px] text-warn">
        The link on the tag now is a plain one, so the count is not written into it.
      </p>
    </Section>

    <Section title="Why copies get caught">
      <ol class="steps">
        <li>
          <span class="n"><Gauge :size="13" /></span>
          <span>At every tap the chip writes the count into the link and signs it. Only the chip can make that signature.</span>
        </li>
        <li>
          <span class="n"><Eye :size="13" /></span>
          <span>The website checks the signature and remembers the highest count it has seen for this tag.</span>
        </li>
        <li>
          <span class="n"><Copy :size="13" /></span>
          <span>A copied link carries an old count. When it is opened again, the website has already seen that number, so it knows it is a copy.</span>
        </li>
      </ol>
      <div class="example mt-3 text-[12px]">
        <p class="mb-1.5 font-semibold">Example</p>
        <p class="flex flex-wrap items-center gap-1.5 text-muted">
          Tap <span class="num">41</span><ArrowRight :size="12" /> tap <span class="num">42</span><ArrowRight :size="12" /> someone sends the link of tap
          <span class="num">42</span> again <ArrowRight :size="12" /> <span class="font-semibold text-danger">refused, already seen</span>
        </p>
      </div>
      <p class="mt-3 flex gap-1.5 text-[11.5px] text-subtle">
        <EyeOff :size="13" class="mt-0.5 shrink-0" />
        This app reads the link the way a phone does whenever it reads the tag, so the count goes up then too.
      </p>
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
