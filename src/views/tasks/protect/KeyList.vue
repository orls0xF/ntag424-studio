<script setup lang="ts">
// KeyList: the five keys of the "Protect with keys" task, in the order they are
// changed (master key last).
//
// Props
//   rows: KeyRow[]                 from useKeyReplacement()
//   mode: 'review' | 'progress'    review: what each key is now and what it becomes;
//                                  progress: live status per key (Saved / Written / Verified)
import { Check, CircleCheck, CircleDashed, CircleHelp, CircleX, LoaderCircle, MoveRight, TriangleAlert } from '@lucide/vue';
import Explain from '../../../components/Explain.vue';
import { keyLabel, type KeyRow } from './replaceKeys';

defineProps<{ rows: KeyRow[]; mode: 'review' | 'progress' }>();

function icon(r: KeyRow) {
  switch (r.phase) {
    case 'done':
      return { is: CircleCheck, cls: 'text-ok' };
    case 'working':
      return { is: LoaderCircle, cls: 'spin text-accent' };
    case 'stopped':
      return r.pendingId ? { is: TriangleAlert, cls: 'text-warn' } : { is: CircleX, cls: 'text-danger' };
    default:
      return { is: CircleDashed, cls: 'text-subtle' };
  }
}

/** The three plain checks shown for a key that has started. */
function steps(r: KeyRow): { label: string; state: 'yes' | 'no' | 'maybe' }[] {
  return [
    { label: 'Saved in your keys file', state: r.saved ? 'yes' : 'no' },
    { label: r.written === null ? 'Maybe written to the tag' : 'Written to the tag', state: r.written === null ? 'maybe' : r.written ? 'yes' : 'no' },
    { label: 'Verified', state: r.verified ? 'yes' : 'no' },
  ];
}
</script>

<template>
  <ol class="divide-y divide-line overflow-hidden rounded-xl border border-line">
    <li v-for="r in rows" :key="r.keyNo" class="flex items-center gap-3 px-4 py-3" :class="r.phase === 'working' ? 'bg-accent-soft/40' : ''">
      <component :is="mode === 'progress' ? icon(r).is : CircleDashed" :size="18" class="shrink-0" :class="mode === 'progress' ? icon(r).cls : 'text-subtle'" aria-hidden="true" />
      <div class="w-36 shrink-0 font-semibold">
        <Explain v-if="r.keyNo === 0" term="master key">Master key</Explain>
        <template v-else>{{ keyLabel(r.keyNo) }}</template>
      </div>

      <!-- Review: now → new -->
      <div v-if="mode === 'review'" class="flex min-w-0 flex-1 flex-wrap items-center gap-2 text-muted">
        <span>{{ r.currentIsFactory ? 'Factory key' : 'Your saved key' }}</span>
        <MoveRight :size="14" class="text-subtle" aria-label="becomes" />
        <span class="text-fg">New secret random key</span>
        <span v-if="r.keyNo === 0" class="chip chip-neutral">Changed last</span>
      </div>

      <!-- Progress -->
      <div v-else class="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1">
        <span v-if="r.phase === 'waiting'" class="text-muted">Waiting</span>
        <span v-else-if="r.phase === 'working'" class="text-fg">Saving, writing and checking…</span>
        <template v-else>
          <span
            v-for="s in steps(r)"
            :key="s.label"
            class="inline-flex items-center gap-1"
            :class="s.state === 'yes' ? 'text-ok' : s.state === 'maybe' ? 'text-warn' : 'text-subtle'"
          >
            <Check v-if="s.state === 'yes'" :size="14" :stroke-width="2.5" />
            <CircleHelp v-else-if="s.state === 'maybe'" :size="14" />
            <CircleDashed v-else :size="14" />
            {{ s.state === 'no' ? `Not ${s.label.charAt(0).toLowerCase()}${s.label.slice(1)}` : s.label }}
          </span>
        </template>
      </div>
    </li>
  </ol>
</template>
