<script setup lang="ts">
// The four rules of a file as large rows, each in the colour of who it lets
// through (a key, green Anyone, red Never), with one plain sentence:
// "Anyone can read this.", "Only Key 0 can rewrite this.", "Never: nobody can
// ever change these rules." A row whose key is unlocked now says so. The rows
// take part in the key traces (data-opens). Reading the rules needs no key.
//
// Props
//   fileNo: 1 | 2 | 3
import { computed } from 'vue';
import { BookOpen, Globe, KeyRound, LockOpen, PencilLine, Settings2, FilePen } from '@lucide/vue';
import type { AccessCond } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { allowFor, fileViews, type FileNo } from '../chipState';
import { RIGHTS, RIGHT_LABELS, accessColor, accessInk, accessLabel, opensAttr, type Right } from '../keys';
import SealIcon from '../SealIcon.vue';
import { readWhoOf, ruleSentence, writeWhoOf } from './rules';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);

const ICONS = { read: BookOpen, write: PencilLine, readWrite: FilePen, change: Settings2 } as const;

function colorOf(c: AccessCond | null): string {
  return c === null ? 'var(--c-subtle)' : accessColor(c);
}
function inkOf(c: AccessCond | null): string {
  return c === null ? 'var(--c-muted)' : accessInk(c);
}
/** The unlocked key passes this rule now. */
function openNow(c: AccessCond | null): boolean {
  return c !== null && c !== FREE && allowFor(c) === 'unlocked';
}

const rows = computed(() =>
  RIGHTS.map((r: Right) => {
    const c = view.value.rights[r];
    return { right: r, cond: c, sentence: ruleSentence(r, c), open: openNow(c) };
  }),
);
/** "anyone can read it", "nobody can rewrite it", "reading needs Key 2 or Key 3" */
function shortLine(who: string, verb: string, noun: string): string {
  if (who === 'Anyone') return `anyone can ${verb}`;
  if (who === 'Nobody') return `nobody can ${verb}`;
  return `${noun} needs ${who}`;
}
const inShort = computed(() => {
  const fs = view.value.settings;
  if (!fs) return null;
  return { read: readWhoOf(fs.access), write: writeWhoOf(fs.access) };
});
</script>

<template>
  <div>
    <ul class="space-y-1.5">
      <li
        v-for="row in rows"
        :key="row.right"
        class="rule cx-dimmable"
        :class="{ unknown: row.cond === null, open: row.open }"
        :style="{ '--rc': colorOf(row.cond), '--ri': inkOf(row.cond), '--hit-color': colorOf(row.cond) }"
        :data-opens="row.cond !== null ? opensAttr(row.cond) : undefined"
      >
        <span class="ic" aria-hidden="true"><component :is="ICONS[row.right]" :size="15" /></span>
        <div class="min-w-0 flex-1">
          <p class="cap">{{ RIGHT_LABELS[row.right].short }}</p>
          <p class="sentence">{{ row.sentence }}</p>
        </div>
        <span class="who">
          <SealIcon v-if="row.cond === NEVER" :size="13" />
          <Globe v-else-if="row.cond === FREE" :size="12" :stroke-width="2.4" />
          <LockOpen v-else-if="row.open" :size="12" :stroke-width="2.4" />
          <KeyRound v-else-if="row.cond !== null" :size="12" :stroke-width="2.4" />
          {{ row.cond === null ? '…' : accessLabel(row.cond) }}
        </span>
      </li>
    </ul>
    <p v-if="inShort" class="mt-2.5 text-[12px] leading-relaxed text-muted">
      In short: <span class="text-fg">{{ shortLine(inShort.read, 'read it', 'reading') }}</span>;
      <span class="text-fg">{{ shortLine(inShort.write, 'rewrite it', 'rewriting') }}</span>.
      <span class="text-subtle">Read &amp; write counts for both. Anyone can see these rules: they are not secret.</span>
    </p>
    <p v-else-if="view.snapshot.settingsNote" class="mt-2 text-[12px] text-warn">{{ view.snapshot.settingsNote }}</p>
  </div>
</template>

<style scoped>
.rule {
  --rc: var(--c-subtle);
  --ri: var(--c-muted);
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 8px 10px 8px 8px;
  border-radius: 11px;
  border: 1px solid color-mix(in srgb, var(--rc) 32%, transparent);
  background: linear-gradient(90deg, color-mix(in srgb, var(--rc) 13%, transparent), color-mix(in srgb, var(--rc) 4%, transparent));
  position: relative;
  overflow: hidden;
}
.rule::before {
  content: '';
  position: absolute;
  left: 0;
  top: 8px;
  bottom: 8px;
  width: 3px;
  border-radius: 0 3px 3px 0;
  background: var(--rc);
}
.rule.unknown {
  border-style: dashed;
  border-color: var(--region-border-hover);
  background: transparent;
}
.rule.open {
  box-shadow: 0 0 18px -8px var(--rc);
}
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  margin-left: 4px;
  flex-shrink: 0;
  border-radius: 9px;
  color: var(--ri);
  background: color-mix(in srgb, var(--rc) 16%, transparent);
}
.cap {
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.07em;
  text-transform: uppercase;
  color: var(--caption, var(--c-subtle));
}
.sentence {
  font-size: 13px;
  font-weight: 550;
  line-height: 1.35;
  color: var(--c-fg);
}
.who {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
  padding: 3px 9px;
  border-radius: 99px;
  font-size: 11.5px;
  font-weight: 700;
  white-space: nowrap;
  color: var(--ri);
  background: color-mix(in srgb, var(--rc) 15%, transparent);
  border: 1px solid color-mix(in srgb, var(--rc) 45%, transparent);
}
</style>
