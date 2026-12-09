<script setup lang="ts">
// The content of a file, for the INFO zone of the file inspector. Plain text,
// no boxes; the only control is the Text / Hex segmented toggle (shared with
// the drawer on the chip, chip.view).
//   open     CC fields, the URI (SDM codes coloured by the key that makes them),
//            text, or hex with offsets
//   locked   a padlock in the colour of the key that can read it (unlocking is an
//            action: the file inspector's ACTIONS zone)
//   never    nobody can read it
//   loading / error / absent
//
// Props
//   fileNo: 1 | 2 | 3
import { computed, ref } from 'vue';
import { Lock } from '@lucide/vue';
import { sdmRanges, type HexRange } from '../../lib/fileSettings';
import { normalizeHex } from '../../lib/hex';
import HexViewer from '../../components/HexViewer.vue';
import { chip, fileViews, summary, type FileNo } from '../chipState';
import { keyColor, keyInk, keyShort, keysOf, opensAttr } from '../keys';
import SealIcon from '../SealIcon.vue';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);
const content = computed(() => view.value.content);
const mode = computed(() => chip.view[props.fileNo]);
function setMode(m: 'text' | 'hex') {
  chip.view[props.fileNo] = m;
}

const readKeys = computed(() => (view.value.readConds ? keysOf(view.value.readConds) : []));

// ---- hex
const showAll = ref(false);
const hexData = computed(() => {
  const data = view.value.snapshot.data;
  if (!data) return '';
  const h = normalizeHex(data);
  if (showAll.value) return h;
  const used = content.value?.used ?? h.length / 2;
  const rows = Math.max(16, Math.ceil(used / 16) * 16);
  return h.slice(0, rows * 2);
});
const totalBytes = computed(() => (view.value.snapshot.data ? normalizeHex(view.value.snapshot.data).length / 2 : 0));
const ranges = computed<HexRange[]>(() => {
  const fs = view.value.settings;
  if (props.fileNo !== 2 || !fs?.sdmEnabled || !summary.link.dynamic) return [];
  return sdmRanges(fs.sdm).map((r) => ({ ...r, name: r.name === 'PICCData' ? 'PICC · PICCData' : r.name === 'SDMMAC' ? 'MAC · SDMMAC' : r.name }));
});
</script>

<template>
  <div>
    <div class="head">
      <p class="info-title m-0!">Content</p>
      <div v-if="view.contentState === 'open' && content" class="seg seg-xs" role="group" aria-label="Show as">
        <button type="button" :aria-pressed="mode === 'text'" @click="setMode('text')">Text</button>
        <button type="button" :aria-pressed="mode === 'hex' && !showAll" @click="setMode('hex'); showAll = false">Hex</button>
        <button v-if="totalBytes > (content.used ?? 0)" type="button" :aria-pressed="mode === 'hex' && showAll" :title="`All ${totalBytes} bytes`" @click="setMode('hex'); showAll = true">Hex all</button>
      </div>
    </div>

    <!-- Locked: who can read it -->
    <p v-if="view.contentState === 'locked'" class="line cx-dimmable" :data-opens="opensAttr(view.readConds)" :style="{ '--hit-color': keyColor(readKeys[0] ?? 0) }">
      <Lock :size="14" :stroke-width="2.4" :style="{ color: keyInk(readKeys[0] ?? 0) }" />
      <span v-for="k in readKeys" :key="k" class="vbadge" :style="{ '--bc': keyColor(k), '--bi': keyInk(k) }">{{ keyShort(k) }}</span>
    </p>

    <!-- Nobody can read it -->
    <p v-else-if="view.contentState === 'never'" class="line" style="color: var(--access-never-ink)"><SealIcon :size="14" /> Never</p>

    <!-- Open -->
    <template v-else-if="view.contentState === 'open' && content">
      <template v-if="mode === 'hex'">
        <HexViewer :hex="hexData" :ranges="ranges" max-height="15rem" />

      </template>
      <dl v-else-if="content.kind === 'cc'" class="info-dl">
        <template v-for="f in content.facts" :key="f.label"><dt>{{ f.label }}</dt><dd>{{ f.value }}</dd></template>
      </dl>
      <p v-else-if="content.kind === 'link'" class="mono-text">
        <template v-if="content.parts"
          ><template v-for="(p, i) in content.parts" :key="i"
            ><span v-if="p.kind === 'text'">{{ p.value }}</span
            ><span v-else class="code" :style="{ color: p.key !== null ? keyInk(p.key) : 'var(--access-free-ink)' }" :title="p.key !== null ? keyShort(p.key) : undefined">{{ p.value }}</span></template
          ></template
        ><template v-else>{{ content.text }}</template>
      </p>
      <p v-else-if="content.kind === 'text'" class="mono-text pre">{{ content.text }}</p>
      <p v-else class="text-[12.5px] text-muted">{{ content.text }}</p>
    </template>

    <p v-else-if="view.contentState === 'error'" class="text-[12.5px] text-warn">{{ view.snapshot.dataNote ?? view.snapshot.settingsNote ?? 'Unreadable' }}</p>
    <p v-else-if="view.contentState === 'absent'" class="text-[12.5px] text-muted">No tag</p>
    <p v-else class="text-[12.5px] text-muted">Reading…</p>
  </div>
</template>

<style scoped>
.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  min-height: 24px;
  margin-bottom: 6px;
}
.seg-xs > button {
  height: 22px;
  padding: 0 8px;
  font-size: 11px;
}
.line {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 600;
}
.mono-text {
  font: 500 12.5px/1.6 var(--font-mono);
  word-break: break-all;
  color: var(--c-fg);
}
.mono-text.pre {
  white-space: pre-wrap;
  word-break: break-word;
  max-height: 14rem;
  overflow: auto;
}
.code {
  font-weight: 700;
}
</style>
