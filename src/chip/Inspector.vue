<script setup lang="ts">
// The inspector panel at the right of the chip: details (INFO zone) and
// actions (ACTIONS zone, a footer) for the selected part (chip.selected),
// rendered by the component registered for its kind in ./inspectors/index.ts. With nothing selected, or no tag on the
// reader, it shows ChipGuide. The body is rebuilt for every part and every new
// tag (app.cardGeneration), so no editor, draft or confirmation of one tag can
// carry over to another, and each part opens scrolled to the top.
// Marked data-inspector so the key traces can reach its actions.
import { computed } from 'vue';
import { X } from '@lucide/vue';
import { app } from '../state/app';
import { chip, partKey, present, select } from './chipState';
import { keyColor, keyInk } from './keys';
import { inspectorFor } from './inspectors';
import ChipGuide from './ChipGuide.vue';

const entry = computed(() => (chip.selected && (present.value || app.swapping) ? inspectorFor(chip.selected) : null));
const bodyKey = computed(() => `${chip.selected}:${app.cardGeneration}`);
const accent = computed(() => {
  const k = partKey(chip.selected);
  return k !== null ? keyColor(k) : 'var(--c-muted)';
});
const accentInk = computed(() => {
  const k = partKey(chip.selected);
  return k !== null ? keyInk(k) : 'var(--c-muted)';
});
</script>

<template>
  <aside data-inspector class="inspector flex min-h-0 flex-col border-l border-line bg-surface" aria-label="Inspector">
    <template v-if="chip.selected && entry">
      <header class="flex shrink-0 items-start gap-3 border-b border-line px-5 py-3.5" :style="{ '--ac': accent }">
        <span class="ic"><component :is="entry.icon" :size="17" /></span>
        <div class="flex min-w-0 flex-1 items-center gap-2 self-center">
          <h2 class="truncate text-[15px] font-semibold tracking-tight">{{ entry.title(chip.selected) }}</h2>
          <span v-if="entry.tag(chip.selected)" class="vbadge" :style="{ '--bc': accent, '--bi': accentInk }">{{ entry.tag(chip.selected) }}</span>
        </div>
        <button type="button" class="btn btn-ghost btn-sm btn-icon -mr-2" aria-label="Close the inspector" title="Close" @click="select(null)"><X :size="15" /></button>
      </header>
      <div :key="bodyKey" class="flex min-h-0 flex-1 flex-col">
        <component :is="entry.component" v-bind="entry.props(chip.selected)" />
      </div>
    </template>
    <div v-else class="flex min-h-0 flex-1 flex-col">
      <ChipGuide />
    </div>
  </aside>
</template>

<style scoped>
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  border-radius: 10px;
  color: var(--ac);
  background: color-mix(in srgb, var(--ac) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--ac) 30%, transparent);
}
</style>
