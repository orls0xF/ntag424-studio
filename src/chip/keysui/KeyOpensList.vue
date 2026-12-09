<script setup lang="ts">
// What one key grants on this tag, for the INFO zone of the key inspector:
// one row per part of the chip (File 02 · NDEF, SDM read counter, Keys,
// Configuration) with a badge per right or role (R, W, RW, C, PICC, MAC, …).
// Same data as the key traces (keyOpens in chipState): each badge takes part in
// the traces (data-opens). Plain information: nothing here is clickable.
//
// Props
//   keyNo: 0..4
import { computed } from 'vue';
import { keyOpens, partFile, present, summary, type ChipPart, type KeyNo, type Opening } from '../chipState';
import { FILE_NUMBERS } from '../../state/summary';
import { keyColor, keyInk, type Right } from '../keys';
import { RIGHT_NAME, RIGHT_SHORT, fileName } from '../panel/names';

const props = defineProps<{ keyNo: KeyNo }>();

function groupTitle(p: ChipPart): string {
  const f = partFile(p);
  if (f !== null) return fileName(f);
  if (p === 'counter') return 'SDM read ctr';
  if (p === 'settings') return 'Configuration';
  return 'Keys';
}

/** Badge text and tooltip of one grant. */
function badgeOf(o: Opening): { text: string; tip: string } {
  const m = /^file:\d:(read|write|readWrite|change)$/.exec(o.id);
  if (m) return { text: RIGHT_SHORT[m[1] as Right], tip: RIGHT_NAME[m[1] as Right] };
  if (o.id === 'file:2:picc') return { text: 'PICC', tip: 'SDM PICCData' };
  if (o.id === 'file:2:mac') return { text: 'MAC', tip: 'SDM MAC' };
  if (o.id === 'counter:read') return { text: 'GetFileCounters', tip: 'Read the SDM read counter' };
  if (o.id === 'settings:change') return { text: 'SetConfiguration', tip: 'Random ID, LRP, failed-auth counter' };
  return { text: 'ChangeKey', tip: 'Change any key' };
}

const groups = computed(() => {
  const out: { part: ChipPart; title: string; items: (Opening & { text: string; tip: string })[] }[] = [];
  for (const o of keyOpens.value[props.keyNo]) {
    let g = out.find((x) => x.part === o.part);
    if (!g) {
      g = { part: o.part, title: groupTitle(o.part), items: [] };
      out.push(g);
    }
    g.items.push({ ...o, ...badgeOf(o) });
  }
  return out;
});

const rulesKnown = computed(() => FILE_NUMBERS.every((n) => summary.files[n].settings !== null));
</script>

<template>
  <div>
    <p v-if="!present" class="text-[12.5px] text-muted">No tag</p>
    <dl v-else-if="groups.length" class="info-dl">
      <template v-for="g in groups" :key="g.part">
        <dt>{{ g.title }}</dt>
        <dd>
          <span
            v-for="o in g.items"
            :key="o.id"
            class="vbadge cx-dimmable"
            :style="{ '--bc': keyColor(keyNo), '--bi': keyInk(keyNo), '--hit-color': keyColor(keyNo) }"
            :data-opens="String(keyNo)"
            :title="o.tip"
            >{{ o.text }}</span
          >
        </dd>
      </template>
    </dl>
    <p v-else-if="rulesKnown" class="text-[12.5px] text-muted">None</p>
    <p v-if="!rulesKnown && present" class="mt-1 text-[12px] text-subtle">Reading…</p>
  </div>
</template>
