<script setup lang="ts">
// A small wax seal (scalloped disc with a cross), the mark of "Never": nobody
// can ever do this. Inherits the text colour.
defineProps<{ size?: number }>();

// Scalloped outline: 10 bumps around a circle.
const BUMPS = 10;
const pts: string[] = [];
for (let i = 0; i <= BUMPS * 2; i++) {
  const a = (Math.PI * i) / BUMPS - Math.PI / 2;
  const r = i % 2 === 0 ? 11.4 : 10.2;
  pts.push(`${(12 + r * Math.cos(a)).toFixed(2)},${(12 + r * Math.sin(a)).toFixed(2)}`);
}
const outline = `M${pts.join('L')}Z`;
</script>

<template>
  <svg :width="size ?? 14" :height="size ?? 14" viewBox="0 0 24 24" aria-hidden="true" class="shrink-0">
    <path :d="outline" fill="currentColor" opacity="0.22" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" />
    <circle cx="12" cy="12" r="6.4" fill="none" stroke="currentColor" stroke-width="1.3" />
    <path d="M9.6 9.6l4.8 4.8M14.4 9.6l-4.8 4.8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
  </svg>
</template>
