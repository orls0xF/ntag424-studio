<script setup lang="ts">
// SummaryRow: one plain-language line of a tag summary: a status icon, a label,
// a short value and a one-sentence meaning, with an optional action on the right.
//
// Props
//   label:  string                                             what the row is about ("Keys")
//   tone:   'ok' | 'warn' | 'danger' | 'neutral' | 'busy'      icon and colour (busy = spinner)
//   value?: string                                             short state ("Factory keys"); or use the `value` slot
// Slots
//   label    replaces the label text (e.g. to add an <Explain>)
//   value    replaces the value text
//   default  the meaning: one plain sentence
//   action   a small button on the right
import { CircleCheck, CircleDashed, CircleX, LoaderCircle, TriangleAlert } from '@lucide/vue';

defineProps<{ label: string; tone: 'ok' | 'warn' | 'danger' | 'neutral' | 'busy'; value?: string }>();

const ICONS = { ok: CircleCheck, warn: TriangleAlert, danger: CircleX, neutral: CircleDashed, busy: LoaderCircle } as const;
const COLORS = { ok: 'text-ok', warn: 'text-warn', danger: 'text-danger', neutral: 'text-subtle', busy: 'text-muted spin' } as const;
const SR = { ok: 'Good', warn: 'Attention', danger: 'Problem', neutral: 'Unknown', busy: 'In progress' } as const;
</script>

<template>
  <div class="flex items-start gap-3 px-4 py-3.5">
    <component :is="ICONS[tone]" :size="18" class="mt-px shrink-0" :class="COLORS[tone]" aria-hidden="true" />
    <span class="sr-only">{{ SR[tone] }}:</span>
    <div class="w-[150px] shrink-0 text-muted">
      <slot name="label">{{ label }}</slot>
    </div>
    <div class="min-w-0 flex-1">
      <p class="font-semibold break-words">
        <slot name="value">{{ value }}</slot>
      </p>
      <div v-if="$slots.default" class="mt-0.5 text-muted">
        <slot />
      </div>
    </div>
    <div v-if="$slots.action" class="shrink-0">
      <slot name="action" />
    </div>
  </div>
</template>
