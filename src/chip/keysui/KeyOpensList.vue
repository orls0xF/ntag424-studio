<script setup lang="ts">
// What one key opens on this tag, grouped by the part of the chip it belongs
// to (file permissions, secure-link roles, tap counter, keys, chip settings).
// Same data as the key traces (keyOpens in chipState): each row takes part in
// the traces (data-opens) and selects its part when clicked.
//
// Props
//   keyNo: 0..4
import { computed, type Component } from 'vue';
import { ChevronRight, CircleGauge, Cpu, FileText, KeyRound, Link } from '@lucide/vue';
import { FILE_META, activeKey, keyOpens, partFile, present, select, summary, type ChipPart, type KeyNo, type Opening } from '../chipState';
import { FILE_NUMBERS } from '../../state/summary';
import { RIGHT_LABELS, keyColor, keyInk, keyLabel, keyShort, type Right } from '../keys';

const props = defineProps<{ keyNo: KeyNo }>();

interface Group {
  part: ChipPart;
  title: string;
  icon: Component;
  items: (Opening & { tag: string | null; icon: Component | null })[];
}

function groupTitle(p: ChipPart): { title: string; icon: Component } {
  const f = partFile(p);
  if (f !== null) return { title: FILE_META[f].title, icon: FileText };
  if (p === 'counter') return { title: 'Tap counter', icon: CircleGauge };
  if (p === 'settings') return { title: 'Chip settings', icon: Cpu };
  return { title: 'Keys', icon: KeyRound };
}

/** A short tag for the row: the permission name ("Read"), or an icon for the other roles. */
function rowStyle(o: Opening): { tag: string | null; icon: Component | null } {
  const m = /^file:\d:(read|write|readWrite|change)$/.exec(o.id);
  if (m) return { tag: RIGHT_LABELS[m[1] as Right].short, icon: null };
  if (o.id === 'file:2:picc' || o.id === 'file:2:mac') return { tag: o.id === 'file:2:picc' ? 'p=' : 'c=', icon: Link };
  if (o.id === 'counter:read') return { tag: null, icon: CircleGauge };
  if (o.id === 'settings:change') return { tag: null, icon: Cpu };
  return { tag: null, icon: KeyRound };
}

const groups = computed<Group[]>(() => {
  const out: Group[] = [];
  for (const o of keyOpens.value[props.keyNo]) {
    let g = out.find((x) => x.part === o.part);
    if (!g) {
      g = { part: o.part, ...groupTitle(o.part), items: [] };
      out.push(g);
    }
    g.items.push({ ...o, ...rowStyle(o) });
  }
  return out;
});

/** How many items need this key besides the always-there master key powers. */
const tagUses = computed(() => keyOpens.value[props.keyNo].filter((o) => o.id !== 'keys:replace' && o.id !== 'settings:change').length);
const rulesKnown = computed(() => FILE_NUMBERS.every((n) => summary.files[n].settings !== null));
const isOpen = computed(() => activeKey.value === props.keyNo);
</script>

<template>
  <div :style="{ '--kc': keyColor(keyNo), '--ki': keyInk(keyNo) }">
    <p v-if="!present" class="text-[12.5px] text-muted">Place a tag on the reader to see what this key opens on it.</p>
    <template v-else>
      <p class="mb-2.5 text-[12px] text-muted">
        <template v-if="isOpen">{{ keyLabel(keyNo) }} is unlocked, so all of this is open now.</template>
        <template v-else-if="tagUses">Unlock {{ keyShort(keyNo) }} to do any of this. Point at the key on the chip to see the lines to each place.</template>
        <template v-else-if="keyNo !== 0 && rulesKnown">Nothing on this tag needs {{ keyShort(keyNo) }} now. It is a spare key: a file’s rules or a secure link can give it a job.</template>
      </p>

      <div v-for="g in groups" :key="g.part" class="group">
        <button type="button" class="group-head" :title="`Show ${g.title}`" @click="select(g.part)">
          <component :is="g.icon" :size="12" />
          <span class="min-w-0 flex-1 truncate text-left">{{ g.title }}</span>
          <ChevronRight :size="12" class="chev" />
        </button>
        <ul class="space-y-1">
          <li v-for="o in g.items" :key="o.id">
            <button
              type="button"
              class="row cx-dimmable"
              :class="{ open: isOpen }"
              :data-opens="String(keyNo)"
              :style="{ '--hit-color': keyColor(keyNo) }"
              @click="select(o.part)"
            >
              <span class="tag">
                <component :is="o.icon" v-if="o.icon" :size="11" :stroke-width="2.4" />
                <template v-else>{{ o.tag }}</template>
                <template v-if="o.icon && o.tag">&nbsp;{{ o.tag }}</template>
              </span>
              <span class="min-w-0 flex-1 text-left">{{ o.label }}</span>
            </button>
          </li>
        </ul>
      </div>

      <p v-if="!rulesKnown" class="text-[12px] text-subtle">Reading the rules of the files…</p>
    </template>
  </div>
</template>

<style scoped>
.group + .group {
  margin-top: 10px;
}
.group-head {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  margin-bottom: 4px;
  padding: 0 2px;
  font-size: 11px;
  font-weight: 600;
  color: var(--c-subtle);
  cursor: pointer;
}
.group-head:hover {
  color: var(--c-fg);
}
.chev {
  opacity: 0;
  transition: opacity 0.15s;
}
.group-head:hover .chev,
.group-head:focus-visible .chev {
  opacity: 1;
}
.row {
  display: flex;
  align-items: center;
  gap: 9px;
  width: 100%;
  padding: 5px 8px;
  border-radius: 8px;
  font-size: 12.5px;
  line-height: 1.35;
  color: var(--c-fg);
  border: 1px solid transparent;
  background: color-mix(in srgb, var(--kc) 5%, transparent);
  cursor: pointer;
  transition: background 0.15s, border-color 0.15s;
}
.row:hover {
  background: color-mix(in srgb, var(--kc) 11%, transparent);
  border-color: color-mix(in srgb, var(--kc) 30%, transparent);
}
.row.open {
  border-color: color-mix(in srgb, var(--kc) 35%, transparent);
}
.tag {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 66px;
  height: 20px;
  padding: 0 6px;
  flex-shrink: 0;
  border-radius: 6px;
  font-size: 10.5px;
  font-weight: 650;
  white-space: nowrap;
  color: var(--ki);
  background: color-mix(in srgb, var(--kc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--kc) 35%, transparent);
}
</style>
