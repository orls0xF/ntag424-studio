<script setup lang="ts">
// Key highlight: while a key is pointed at (chip.hoveredKey), the screen root
// carries data-tracing="N". CSS does the rest (chip.css), opacity only:
//   - that key's copper traces on the board brighten, the others dim (.cx-wire, BoardTraces.vue);
//   - every .cx-dimmable element that key does not open fades back.
// An element is opened by key N when its data-opens lists N (space-separated
// key numbers, e.g. data-opens="2 3"); this works anywhere under the root,
// inspector included. Nothing is measured here: the traces are routed by
// BoardTraces.vue only when the layout changes.
import { onBeforeUnmount, watch } from 'vue';
import { chip } from './chipState';

const props = defineProps<{ root: HTMLElement | null }>();

watch(
  () => [chip.hoveredKey, props.root] as const,
  ([k, root], old) => {
    const before = old?.[1];
    if (before && before !== root) before.removeAttribute('data-tracing');
    if (!root) return;
    if (k === null) root.removeAttribute('data-tracing');
    else root.setAttribute('data-tracing', String(k));
  },
  { immediate: true },
);
onBeforeUnmount(() => props.root?.removeAttribute('data-tracing'));
</script>

<template>
  <span hidden />
</template>
