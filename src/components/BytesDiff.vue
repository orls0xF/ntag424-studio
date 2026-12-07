<script setup lang="ts">
// Byte-level diff of two equal-purpose hex blobs (e.g. ChangeFileSettings data
// before and after). Changed bytes are highlighted; added/removed tails are marked.
import { computed } from 'vue';
import { normalizeHex } from '../lib/hex';

const props = defineProps<{ before: string | null; after: string; beforeLabel?: string; afterLabel?: string }>();

function pairs(h: string): string[] {
  const n = normalizeHex(h);
  const out: string[] = [];
  for (let i = 0; i + 1 < n.length; i += 2) out.push(n.slice(i, i + 2));
  return out;
}

const a = computed(() => (props.before ? pairs(props.before) : []));
const b = computed(() => pairs(props.after));
const len = computed(() => Math.max(a.value.length, b.value.length));
const changedCount = computed(() => {
  let c = 0;
  for (let i = 0; i < len.value; i++) if (a.value[i] !== b.value[i]) c++;
  return c;
});
</script>

<template>
  <div class="space-y-1.5 rounded-lg border border-line bg-surface-2 p-3 font-mono text-[12px]">
    <div v-if="before !== null" class="flex gap-3">
      <span class="w-14 shrink-0 font-sans text-xs text-subtle">{{ beforeLabel ?? 'Current' }}</span>
      <span class="flex flex-wrap gap-x-1 gap-y-0.5">
        <span
          v-for="i in len"
          :key="i"
          class="rounded-sm px-0.5"
          :class="a[i - 1] === undefined ? 'opacity-30' : a[i - 1] !== b[i - 1] ? 'bg-danger-soft text-danger line-through decoration-1' : 'text-muted'"
        >{{ a[i - 1] ?? '··' }}</span>
      </span>
    </div>
    <div class="flex gap-3">
      <span class="w-14 shrink-0 font-sans text-xs text-subtle">{{ afterLabel ?? 'New' }}</span>
      <span class="flex flex-wrap gap-x-1 gap-y-0.5">
        <span
          v-for="i in len"
          :key="i"
          class="rounded-sm px-0.5"
          :class="b[i - 1] === undefined ? 'opacity-30' : before !== null && a[i - 1] !== b[i - 1] ? 'bg-ok-soft text-ok font-semibold' : 'text-fg'"
        >{{ b[i - 1] ?? '··' }}</span>
      </span>
    </div>
    <p v-if="before !== null" class="pt-1 font-sans text-xs text-subtle">
      {{ changedCount === 0 ? 'No byte changes.' : `${changedCount} byte${changedCount === 1 ? '' : 's'} differ · ${b.length} bytes total` }}
    </p>
  </div>
</template>
