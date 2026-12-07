<script setup lang="ts">
// RiskNotice: ONE short line (icon, bold title, optional few words) for
// something the user must know before acting. No box: information never looks
// like a control.
//
// Props
//   variant?: 'info' | 'warning' | 'irreversible'   default 'info'
//             info          neutral
//             warning       a risk the user can still recover from (amber)
//             irreversible  a permanent change (red); title defaults to "Irreversible"
//   title?:   string                                 bold part of the line
// Slots
//   default   a few more words on the same line
//   actions   optional buttons after the line
import { computed } from 'vue';
import { Info, OctagonAlert, TriangleAlert } from '@lucide/vue';

const props = withDefaults(defineProps<{ variant?: 'info' | 'warning' | 'irreversible'; title?: string }>(), {
  variant: 'info',
  title: undefined,
});

const STYLES = {
  info: { icon: Info, cls: 'text-muted', titleCls: 'text-fg' },
  warning: { icon: TriangleAlert, cls: 'text-warn', titleCls: '' },
  irreversible: { icon: OctagonAlert, cls: 'text-danger', titleCls: '' },
} as const;

const style = computed(() => STYLES[props.variant]);
const heading = computed(() => props.title ?? (props.variant === 'irreversible' ? 'Irreversible' : ''));
</script>

<template>
  <div class="flex flex-wrap items-start gap-x-2 gap-y-1 text-[13px]" :class="style.cls" role="note">
    <component :is="style.icon" :size="16" class="mt-0.5 shrink-0" />
    <p class="min-w-0 flex-1">
      <span v-if="heading" class="font-semibold" :class="style.titleCls">{{ heading }}</span><template v-if="heading && $slots.default"> · </template>
      <span v-if="$slots.default" class="text-fg/90"><slot /></span>
    </p>
    <div v-if="$slots.actions" class="flex flex-wrap gap-2">
      <slot name="actions" />
    </div>
  </div>
</template>
