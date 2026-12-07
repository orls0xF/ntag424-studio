<script setup lang="ts">
// Odometer: digits on rolling wheels; when the value changes, each wheel rolls
// to its new digit. Leading zeros are dimmed. With `value` null the wheels show
// dashes. Reduced motion: the digits change without rolling.
//
// Props
//   value:   number | null
//   digits?: number   number of wheels (default 6)
import { computed } from 'vue';

const props = withDefaults(defineProps<{ value: number | null; digits?: number }>(), { digits: 6 });

const wheels = computed(() => {
  if (props.value === null) return Array.from({ length: props.digits }, () => ({ d: null as number | null, lead: true }));
  const s = String(Math.max(0, Math.floor(props.value))).padStart(props.digits, '0').slice(-props.digits);
  const firstSig = s.search(/[1-9]/);
  return [...s].map((c, i) => ({ d: Number(c), lead: firstSig === -1 ? i < s.length - 1 : i < firstSig }));
});
</script>

<template>
  <div class="odo" role="img" :aria-label="value === null ? 'Not known' : String(value)">
    <span v-for="(w, i) in wheels" :key="i" class="wheel" :class="{ lead: w.lead }">
      <span v-if="w.d === null" class="dash">–</span>
      <span v-else class="strip" :style="{ transform: `translateY(-${w.d * 10}%)` }">
        <span v-for="n in 10" :key="n">{{ n - 1 }}</span>
      </span>
    </span>
  </div>
</template>

<style scoped>
.odo {
  display: inline-flex;
  gap: 3px;
  padding: 4px;
  border-radius: 10px;
  background: linear-gradient(180deg, color-mix(in srgb, var(--etch) 8%, transparent), transparent);
  border: 1px solid var(--region-border);
}
.wheel {
  position: relative;
  display: inline-block;
  width: 1.05em;
  height: 1.4em;
  overflow: hidden;
  border-radius: 5px;
  font: 600 21px/1.4em var(--font-mono);
  text-align: center;
  color: var(--c-fg);
  background: linear-gradient(180deg, var(--drawer-inset) 0%, var(--drawer-bg) 45%, var(--drawer-bg) 55%, var(--drawer-inset) 100%);
  box-shadow: inset 0 1px 2px rgb(0 0 0 / 0.35), inset 0 -1px 0 rgb(255 255 255 / 0.04);
}
.wheel::after {
  content: '';
  position: absolute;
  inset: 0;
  background: linear-gradient(180deg, rgb(0 0 0 / 0.28), transparent 30%, transparent 70%, rgb(0 0 0 / 0.28));
  pointer-events: none;
}
:global(:root:not(.dark)) .wheel::after {
  background: linear-gradient(180deg, rgb(0 0 0 / 0.08), transparent 30%, transparent 70%, rgb(0 0 0 / 0.08));
}
.wheel.lead {
  color: var(--c-subtle);
  opacity: 0.55;
}
.strip {
  display: flex;
  flex-direction: column;
  height: 1000%;
  transition: transform 0.8s cubic-bezier(0.2, 0.9, 0.25, 1.15);
}
.strip > span {
  height: 10%;
}
.dash {
  color: var(--c-subtle);
}
@media (prefers-reduced-motion: reduce) {
  .strip {
    transition: none;
  }
}
</style>
