<script setup lang="ts">
// Who may do what with a file, in two layers:
//   1. what it means: who can read it and who can rewrite it ("Read: Key 2 or
//      Key 3", "Rewrite: Key 3"), each key in its colour, because Read & write
//      counts for both;
//   2. the four rules as stored on the tag, one compact row each (icon, rule,
//      who), the plain sentence as a tooltip. A row whose key is unlocked now
//      shows an open padlock.
// Rows take part in the key traces (data-opens). Reading the rules needs no key.
//
// Props
//   fileNo: 1 | 2 | 3
import { computed } from 'vue';
import { BookOpen, FilePen, Globe, KeyRound, LockOpen, PencilLine, Settings2 } from '@lucide/vue';
import type { AccessCond } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { allowFor, fileViews, type FileNo } from '../chipState';
import { RIGHTS, RIGHT_LABELS, accessColor, accessInk, accessLabel, keyColor, keyInk, keyShort, keysOf, opensAttr, type Right } from '../keys';
import SealIcon from '../SealIcon.vue';
import { ruleSentence } from './rules';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);

const ICONS = { read: BookOpen, write: PencilLine, readWrite: FilePen, change: Settings2 } as const;
const LABELS: Record<Right, string> = { read: 'Read', write: 'Write', readWrite: 'Both', change: 'Change rules' };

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
    const tip = r === 'readWrite' ? `${RIGHT_LABELS.readWrite.short}: one key that can do both. ${ruleSentence(r, c)}` : ruleSentence(r, c);
    return { right: r, cond: c, tip, open: openNow(c) };
  }),
);

/** Who can effectively read / rewrite: anyone, nobody, or the keys (each in its colour). */
type Who = { kind: 'anyone' } | { kind: 'nobody' } | { kind: 'keys'; keys: number[] };
function whoOf(conds: AccessCond[] | null): Who | null {
  if (!conds) return null;
  if (conds.includes(FREE)) return { kind: 'anyone' };
  const keys = keysOf(conds);
  return keys.length ? { kind: 'keys', keys } : { kind: 'nobody' };
}
const effective = computed(() => [
  { id: 'read', label: 'Who can read it', who: whoOf(view.value.readConds) },
  { id: 'write', label: 'Who can rewrite it', who: whoOf(view.value.writeConds) },
]);
</script>

<template>
  <div>
    <!-- What it means -->
    <dl v-if="view.settings" class="effective">
      <div v-for="e in effective" :key="e.id" class="eff-row">
        <dt>{{ e.label }}</dt>
        <dd>
          <template v-if="e.who?.kind === 'anyone'"><span class="tok" style="--tc: var(--access-free); color: var(--access-free-ink)"><Globe :size="11" :stroke-width="2.4" /> Anyone</span></template>
          <template v-else-if="e.who?.kind === 'nobody'"><span class="tok" style="--tc: var(--access-never); color: var(--access-never-ink)"><SealIcon :size="12" /> Nobody</span></template>
          <template v-else-if="e.who?.kind === 'keys'">
            <template v-for="(k, i) in e.who.keys" :key="k">
              <span v-if="i" class="or">or</span>
              <span class="tok" :style="{ '--tc': keyColor(k), color: keyInk(k) }">{{ keyShort(k) }}</span>
            </template>
          </template>
        </dd>
      </div>
    </dl>

    <!-- The four rules on the tag -->
    <p class="mt-3 mb-1.5 text-[11.5px] text-subtle">The four rules on the tag (anyone can see them: they are not secret):</p>
    <ul class="space-y-1">
      <li
        v-for="row in rows"
        :key="row.right"
        class="rule cx-dimmable"
        :class="{ unknown: row.cond === null, open: row.open }"
        :style="{ '--rc': colorOf(row.cond), '--ri': inkOf(row.cond), '--hit-color': colorOf(row.cond) }"
        :data-opens="row.cond !== null ? opensAttr(row.cond) : undefined"
        :title="row.tip"
      >
        <span class="ic" aria-hidden="true"><component :is="ICONS[row.right]" :size="13" /></span>
        <span class="min-w-0 flex-1 truncate text-[12.5px] font-medium">
          {{ LABELS[row.right] }}<span v-if="row.right === 'readWrite'" class="text-subtle"> (read &amp; write)</span>
        </span>
        <span class="who">
          <SealIcon v-if="row.cond === NEVER" :size="12" />
          <Globe v-else-if="row.cond === FREE" :size="11" :stroke-width="2.4" />
          <LockOpen v-else-if="row.open" :size="11" :stroke-width="2.6" />
          <KeyRound v-else-if="row.cond !== null" :size="11" :stroke-width="2.4" />
          {{ row.cond === null ? '…' : accessLabel(row.cond) }}
        </span>
      </li>
    </ul>
    <p v-if="!view.settings && view.snapshot.settingsNote" class="mt-2 text-[12px] text-warn">{{ view.snapshot.settingsNote }}</p>
  </div>
</template>

<style scoped>
.effective {
  display: grid;
  gap: 6px;
  padding: 10px 12px;
  border-radius: 11px;
  border: 1px solid var(--c-border);
  background: var(--c-surface-2);
}
.eff-row {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 12.5px;
}
.eff-row dt {
  width: 122px;
  flex-shrink: 0;
  color: var(--c-muted);
}
.eff-row dd {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
}
.tok {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 1px 8px;
  border-radius: 99px;
  font-size: 12px;
  font-weight: 700;
  background: color-mix(in srgb, var(--tc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--tc) 45%, transparent);
}
.or {
  font-size: 11.5px;
  color: var(--c-subtle);
}
.rule {
  --rc: var(--c-subtle);
  --ri: var(--c-muted);
  position: relative;
  display: flex;
  align-items: center;
  gap: 9px;
  min-height: 32px;
  padding: 3px 6px 3px 4px;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--rc) 25%, transparent);
  background: color-mix(in srgb, var(--rc) 6%, transparent);
}
.rule.unknown {
  border-style: dashed;
  border-color: var(--region-border-hover);
  background: transparent;
}
.rule.open {
  box-shadow: 0 0 14px -8px var(--rc);
}
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  flex-shrink: 0;
  border-radius: 7px;
  color: var(--ri);
  background: color-mix(in srgb, var(--rc) 14%, transparent);
}
.who {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
  padding: 1px 8px;
  border-radius: 99px;
  font-size: 11.5px;
  font-weight: 700;
  white-space: nowrap;
  color: var(--ri);
  background: color-mix(in srgb, var(--rc) 15%, transparent);
  border: 1px solid color-mix(in srgb, var(--rc) 45%, transparent);
}
</style>
