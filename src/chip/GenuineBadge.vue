<script setup lang="ts">
// Result of the originality check: a holographic "Genuine NXP" seal once the
// chip's NXP signature checked out, a red badge when it did not, otherwise a
// dashed "Not checked yet".
import { computed } from 'vue';
import { BadgeCheck, LoaderCircle, ShieldQuestion, ShieldX } from '@lucide/vue';
import { summary } from './chipState';

const state = computed(() => (summary.checkingGenuine ? 'checking' : summary.genuine));
</script>

<template>
  <div v-if="state === 'yes'" class="holo" title="The chip carries a valid NXP signature: it is a real NTAG 424 DNA.">
    <BadgeCheck :size="16" :stroke-width="2.4" />
    <span><span class="block text-[12.5px] leading-tight font-bold">Genuine NXP</span><span class="block text-[10px] leading-tight font-semibold opacity-75">signature checked</span></span>
  </div>
  <div v-else-if="state === 'no'" class="badge bad"><ShieldX :size="15" /> Not genuine</div>
  <div v-else-if="state === 'checking'" class="badge"><LoaderCircle :size="14" class="spin" /> Checking…</div>
  <div v-else class="badge dashed" title="Select Identity and use “Check it is genuine”."><ShieldQuestion :size="14" /> Not checked yet</div>
</template>

<style scoped>
.badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 26px;
  padding: 0 9px;
  border-radius: 9px;
  font-size: 11.5px;
  font-weight: 600;
  color: var(--c-muted);
  border: 1px solid var(--region-border-hover);
  white-space: nowrap;
}
.badge.dashed {
  border-style: dashed;
}
.badge.bad {
  color: var(--access-never-ink);
  border-color: color-mix(in srgb, var(--access-never) 50%, transparent);
  background: color-mix(in srgb, var(--access-never) 10%, transparent);
}
.holo {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 5px 12px 5px 9px;
  border-radius: 10px;
  color: #1b1530;
  background: linear-gradient(115deg, #ffd6f5, #c8f7ff, #fff6c2, #d9c6ff, #b9ffe1, #ffd6f5);
  background-size: 320% 100%;
  box-shadow: 0 0 0 1px rgb(255 255 255 / 0.5) inset, 0 4px 18px -4px rgb(180 140 255 / 0.55);
  overflow: hidden;
  animation: holo 6s linear infinite;
  white-space: nowrap;
}
.holo::after {
  content: '';
  position: absolute;
  inset: 0;
  background: linear-gradient(105deg, transparent 35%, rgb(255 255 255 / 0.75) 48%, transparent 60%);
  background-size: 250% 100%;
  animation: sheen 3.2s ease-in-out infinite;
  mix-blend-mode: soft-light;
}
@keyframes holo {
  to {
    background-position: 320% 0;
  }
}
@keyframes sheen {
  0% {
    background-position: 130% 0;
  }
  60%,
  100% {
    background-position: -120% 0;
  }
}
@media (prefers-reduced-motion: reduce) {
  .holo,
  .holo::after {
    animation: none;
  }
}
</style>
