<script setup lang="ts">
// What the inspector shows when nothing is selected, in two zones.
//   INFO     the issues anyone could abuse (one plain line each) and the colour
//            key (one coloured chip per key, Anyone, Never). No tag: only the colour key.
//   ACTIONS  one button per issue: the guided task that fixes it, or the part to open.
import { computed, type Component } from 'vue';
import { CircleCheck, CircleHelp, TriangleAlert } from '@lucide/vue';
import { TASKS } from '../views/tasks/tasks';
import { openTask } from '../state/app';
import { activeKey, partFile, present, select, summary, KEY_NUMBERS } from './chipState';
import { keyColor, keyInk, keyShort } from './keys';
import { keysUnchecked, safetyIssues } from './safety';
import { fileName } from './panel/names';
import ActionButton from './ActionButton.vue';
import PanelZones from './panel/PanelZones.vue';
import SealIcon from './SealIcon.vue';

const rulesKnown = computed(() => !!summary.files[2].settings);

/** One button per issue, in the same order as the lines. */
const fixes = computed(() => {
  if (!present.value || !rulesKnown.value) return [];
  const out: { id: string; label: string; icon?: Component; run: () => void }[] = safetyIssues.value.map((i) => {
    const fix = i.fix;
    if (fix) return { id: i.id, label: fix.label, icon: TASKS.find((t) => t.id === fix.task)?.icon, run: () => openTask(fix.task) };
    const n = partFile(i.part);
    return { id: i.id, label: `Open ${n ? fileName(n) : i.part}`, run: () => select(i.part) };
  });
  if (keysUnchecked.value) out.push({ id: 'check-key-0', label: 'Check Key 0', run: () => select('key:0') });
  return out;
});
</script>

<template>
  <PanelZones>
    <template #info>
      <template v-if="present && rulesKnown">
        <p class="info-title">Issues</p>
        <ul class="issues" aria-label="Issues">
          <li v-for="i in safetyIssues" :key="i.id" class="issue">
            <TriangleAlert :size="14" class="shrink-0 text-warn" />
            <span class="min-w-0 flex-1 truncate" :title="i.text">{{ i.text }}</span>
          </li>
          <li v-if="keysUnchecked" class="issue">
            <CircleHelp :size="14" class="shrink-0 text-subtle" />
            <span class="min-w-0 flex-1 truncate">Key 0 · unknown</span>
          </li>
          <li v-if="!safetyIssues.length && !keysUnchecked" class="issue text-ok">
            <CircleCheck :size="14" class="shrink-0" /> <span>None</span>
          </li>
        </ul>
      </template>

      <p class="info-title">Colours</p>
      <ul class="chips" aria-label="Colour key">
        <li v-for="n in KEY_NUMBERS" :key="n" class="kchip" :style="{ '--cc': keyColor(n), color: keyInk(n) }" :class="{ on: activeKey === n }">
          {{ keyShort(n) }}<template v-if="activeKey === n"> · unlocked</template>
        </li>
        <li class="kchip" style="--cc: var(--access-free); color: var(--access-free-ink)">Anyone</li>
        <li class="kchip" style="--cc: var(--access-never); color: var(--access-never-ink)"><SealIcon :size="12" /> Never</li>
      </ul>
    </template>

    <template v-if="fixes.length" #actions>
      <div class="act-grid">
        <ActionButton v-for="f in fixes" :key="f.id" class="wide" :label="f.label" :icon="f.icon" @click="f.run()" />
      </div>
    </template>
  </PanelZones>
</template>

<style scoped>
.issues {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.issue {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
}
.kchip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 22px;
  padding: 0 8px;
  border-radius: 6px;
  font-size: 11.5px;
  font-weight: 650;
  background: color-mix(in srgb, var(--cc) 16%, transparent);
  box-shadow: inset 3px 0 0 var(--cc);
  cursor: default;
}
.kchip.on {
  color: #11151b !important;
  background: var(--cc);
}
</style>
