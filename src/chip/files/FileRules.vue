<script setup lang="ts">
// The four access rights of a file, for the INFO zone: R / W / RW / C, each with
// a badge in the colour of who it lets through (key colour, green Anyone, red
// Never). A right whose key is unlocked now shows an open padlock. Badges take
// part in the key traces (data-opens). Reading the rights needs no key.
//
// Props
//   fileNo: 1 | 2 | 3
import { computed } from 'vue';
import { LockOpen } from '@lucide/vue';
import type { AccessCond } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { allowFor, fileViews, type FileNo } from '../chipState';
import { RIGHTS, accessColor, accessInk, accessLabel, opensAttr, type Right } from '../keys';
import SealIcon from '../SealIcon.vue';
import { RIGHT_NAME, RIGHT_SHORT } from '../panel/names';
import { ruleSentence } from './rules';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);

function colorOf(c: AccessCond | null): string {
  return c === null ? 'var(--c-subtle)' : accessColor(c);
}
function inkOf(c: AccessCond | null): string {
  return c === null ? 'var(--c-muted)' : accessInk(c);
}

const rows = computed(() =>
  RIGHTS.map((r: Right) => {
    const c = view.value.rights[r];
    return { right: r, cond: c, tip: ruleSentence(r, c), open: c !== null && c !== FREE && allowFor(c) === 'unlocked' };
  }),
);
</script>

<template>
  <div>
    <dl class="info-dl rights">
      <template v-for="row in rows" :key="row.right">
        <dt :title="RIGHT_NAME[row.right]">{{ RIGHT_SHORT[row.right] }}</dt>
        <dd>
          <span
            class="vbadge cx-dimmable"
            :style="{ '--bc': colorOf(row.cond), '--bi': inkOf(row.cond), '--hit-color': colorOf(row.cond) }"
            :data-opens="row.cond !== null ? opensAttr(row.cond) : undefined"
            :title="row.tip"
          >
            <SealIcon v-if="row.cond === NEVER" :size="11" />
            <LockOpen v-else-if="row.open" :size="11" :stroke-width="2.6" />
            {{ row.cond === null ? '…' : accessLabel(row.cond) }}
          </span>
        </dd>
      </template>
    </dl>
    <p v-if="!view.settings && view.snapshot.settingsNote" class="mt-2 text-[12px] text-warn">{{ view.snapshot.settingsNote }}</p>
  </div>
</template>

<style scoped>
.rights {
  grid-template-columns: max-content minmax(0, 1fr) max-content minmax(0, 1fr);
}
</style>
