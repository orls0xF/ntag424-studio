<script setup lang="ts">
// KeyList: the five keys of the "Protect with keys" task, in the order they are
// changed (master key last).
//
// Props
//   rows: KeyRow[]                 from useKeyReplacement()
//   mode: 'review' | 'progress'    review: per key include/skip, new value (editable), version, old value;
//                                  progress: live status per key (Saved / Written / Verified)
import { Check, CircleCheck, CircleDashed, CircleHelp, CircleX, Dices, LoaderCircle, TriangleAlert } from '@lucide/vue';
import { randomKeyHex } from '../../../state/knownKeys';
import KeyMark from '../../../chip/KeyMark.vue';
import { keyLabel, rowProblem, type KeyRow } from './replaceKeys';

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
    { label: 'Saved', state: r.saved ? 'yes' : 'no' },
    { label: r.written === null ? 'Maybe written' : 'Written', state: r.written === null ? 'maybe' : r.written ? 'yes' : 'no' },
    { label: 'Verified', state: r.verified ? 'yes' : 'no' },
  ];
}
</script>

<template>
  <ol class="divide-y divide-line">
    <li v-for="r in rows" :key="r.keyNo" class="flex items-center gap-3 py-2.5">
      <component :is="icon(r).is" v-if="mode === 'progress'" :size="18" class="shrink-0" :class="icon(r).cls" aria-hidden="true" />
      <label v-if="mode === 'review'" class="flex w-28 shrink-0 items-center gap-2 font-semibold">
        <input v-model="r.include" type="checkbox" class="checkbox" :aria-label="`Replace ${keyLabel(r.keyNo)}`" />
        <KeyMark :key-no="r.keyNo" :length="22" /> {{ keyLabel(r.keyNo) }}
      </label>
      <div v-else class="flex w-24 shrink-0 items-center gap-2 font-semibold" :class="{ 'text-subtle': !r.include }">
        <KeyMark :key-no="r.keyNo" :length="22" /> {{ keyLabel(r.keyNo) }}
      </div>

      <!-- Review: old → new value, version -->
      <div v-if="mode === 'review'" class="min-w-0 flex-1" :class="{ 'opacity-50': !r.include }">
        <div class="flex flex-wrap items-center gap-1.5">
          <input
            v-if="r.keyNo !== 0"
            v-model="r.oldHex"
            class="input mono h-8 w-[200px] text-[11.5px]"
            :placeholder="`old: ${r.currentIsFactory ? 'factory' : r.current.kind === 'vault' ? 'Your keys' : 'known'}`"
            aria-label="Old value"
            autocomplete="off"
            spellcheck="false"
            :disabled="!r.include"
          />
          <span v-else class="w-[200px] text-muted">old: {{ r.currentIsFactory ? 'factory' : 'checked' }} · last</span>
          <span class="text-subtle">→</span>
          <input v-model="r.newHex" class="input mono h-8 min-w-0 flex-1 text-[11.5px]" aria-label="New value" autocomplete="off" spellcheck="false" :disabled="!r.include" />
          <button type="button" class="btn btn-sm btn-icon" title="Random" aria-label="Random value" :disabled="!r.include" @click="r.newHex = randomKeyHex()"><Dices :size="13" /></button>
          <input v-model.number="r.version" type="number" min="0" max="255" class="input mono h-8 w-16 text-[11.5px]" title="Version" aria-label="Version" :disabled="!r.include" />
        </div>
        <p v-if="rowProblem(r)" class="field-error">{{ rowProblem(r) }}</p>
      </div>

      <!-- Progress -->
      <div v-else class="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1">
        <span v-if="!r.include" class="text-subtle">skipped</span>
        <span v-else-if="r.phase === 'waiting'" class="text-muted">waiting</span>
        <span v-else-if="r.phase === 'working'" class="text-fg">save · ChangeKey · verify…</span>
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
