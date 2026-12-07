<script setup lang="ts">
// LinkText: a secure link in monospace, with its two codes highlighted
// (p = scrambled tag data, c = signature). Any other link is shown as is.
import { computed } from 'vue';

const props = defineProps<{ url: string }>();

const CODES = /^(.*[?&]p=)([0-9A-Fa-f]+)(&c=)([0-9A-Fa-f]+)(.*)$/;

const parts = computed(() => {
  const m = CODES.exec(props.url);
  if (!m) return null;
  return { head: m[1], p: m[2], mid: m[3], c: m[4], tail: m[5] };
});
</script>

<template>
  <span class="font-mono text-[12.5px] leading-5 break-all">
    <template v-if="parts">{{ parts.head }}<span class="rounded-sm bg-info-soft text-info">{{ parts.p }}</span>{{ parts.mid }}<span class="rounded-sm bg-ok-soft text-ok">{{ parts.c }}</span>{{ parts.tail }}</template>
    <template v-else>{{ url }}</template>
  </span>
</template>
