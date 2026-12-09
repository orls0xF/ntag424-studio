<script setup lang="ts">
// TAMPER LOOP (NTAG 424 DNA TagTamper only): the detection wire on the chip's
// two tamper pads, drawn as a copper loop. Whole = closed, broken with amber
// gap = open now, dashed = detection off or not read. "Ever opened" is the
// permanent status (TTPermStatus). The R pad shows who may read the loop
// (GetTTStatus, TTStatusKey) when the app knows it.
import { computed } from 'vue';
import type { TtState } from '../lib/types';
import Explain from '../components/Explain.vue';
import Region from './Region.vue';
import PermissionBadge from './PermissionBadge.vue';
import { present, summary } from './chipState';
import { ttFacts } from './chipConfig';
import { TERMS } from './terms';

const tt = computed(() => (present.value ? summary.tt : null));
/** How the wire is drawn. */
const look = computed<'closed' | 'open' | 'dashed'>(() => {
  const c = tt.value?.curr;
  return c === 'close' ? 'closed' : c === 'open' ? 'open' : 'dashed';
});
const STATE_WORD: Record<TtState, string> = { close: 'closed', open: 'open', invalid: 'off', unknown: '?' };
const rows = computed(() => {
  const t = tt.value;
  if (!present.value) return [{ id: 'now', label: 'Now', value: '–', tone: '' }];
  if (t && t.curr === 'invalid' && t.perm === 'invalid') return [{ id: 'det', label: 'Detection', value: 'off', tone: '' }];
  return [
    { id: 'now', label: 'Now', value: t ? STATE_WORD[t.curr] : '–', tone: t?.curr === 'open' ? 'warn' : '' },
    { id: 'ever', label: 'Ever opened', value: t ? (t.perm === 'open' ? 'yes' : t.perm === 'close' ? 'no' : STATE_WORD[t.perm]) : '–', tone: t?.perm === 'open' ? 'warn' : '' },
  ];
});
</script>

<template>
  <Region caption="Tamper loop" part="tamper">
    <svg class="loop" :class="look" viewBox="0 0 180 34" aria-hidden="true">
      <rect class="pin" x="2" y="7" width="8" height="7" rx="1.5" />
      <rect class="pin" x="2" y="20" width="8" height="7" rx="1.5" />
      <path v-if="look !== 'open'" class="wire" d="M10 10.5 H164 Q174 10.5 174 17 Q174 23.5 164 23.5 H10" />
      <template v-else>
        <path class="wire" d="M10 10.5 H82" />
        <path class="wire" d="M100 10.5 H164 Q174 10.5 174 17 Q174 23.5 164 23.5 H10" />
        <circle class="end" cx="82" cy="10.5" r="2.2" />
        <circle class="end" cx="100" cy="10.5" r="2.2" />
      </template>
    </svg>
    <dl class="space-y-1.5 text-[12.5px]">
      <div v-for="r in rows" :key="r.id" class="flex items-center justify-between gap-2">
        <dt class="flex min-w-0 items-center gap-1 text-muted">
          <Explain v-if="r.id === 'det'" :title="TERMS.tagTamper.title" :text="TERMS.tagTamper.text">{{ r.label }}</Explain>
          <template v-else>{{ r.label }}</template>
        </dt>
        <dd class="shrink-0 font-semibold whitespace-nowrap" :class="r.tone === 'warn' ? 'text-warn' : r.value === '–' ? 'text-subtle' : 'text-fg'">{{ r.value }}</dd>
      </div>
    </dl>
    <p v-if="present && summary.ttNote && !tt" class="mt-1.5 text-[12px] text-subtle">{{ summary.ttNote }}</p>
    <div class="pad-row">
      <PermissionBadge label="R" title="Read the loop (GetTTStatus)" :cond="present ? ttFacts.readCond : null" trace="tamper:read" side="left" />
    </div>
  </Region>
</template>

<style scoped>
.loop {
  display: block;
  width: 100%;
  height: 34px;
  margin: -2px 0 6px;
}
.pin {
  fill: var(--gold-2);
  opacity: 0.9;
}
.wire {
  fill: none;
  stroke: var(--coil-hi);
  stroke-width: 2;
  stroke-linecap: round;
}
.loop.dashed .wire {
  stroke: var(--c-subtle);
  stroke-dasharray: 3 4;
}
.end {
  fill: var(--c-warn);
}
.loop.open .wire {
  stroke: var(--coil);
}
/* The pad sits on the region's left edge (the side facing the gutter). */
.pad-row {
  display: flex;
  margin: 10px 0 0 -13px;
}
</style>
