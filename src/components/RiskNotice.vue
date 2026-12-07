<script setup lang="ts">
// RiskNotice: a calm but clear notice box for things the user should know
// before acting.
//
// Props
//   variant?: 'info' | 'warning' | 'irreversible'   default 'info'
//             info          neutral context ("Nothing on the tag changes.")
//             warning       a risk the user can still recover from
//             irreversible  a permanent change; title defaults to "This cannot be undone"
//   title?:   string                                 bold first line (optional for info/warning)
// Slots
//   default   the explanation: say what will change, in plain words
//   actions   optional buttons under the text
import { computed } from 'vue';
import { Info, OctagonAlert, TriangleAlert } from '@lucide/vue';

const props = withDefaults(defineProps<{ variant?: 'info' | 'warning' | 'irreversible'; title?: string }>(), {
  variant: 'info',
  title: undefined,
});

const STYLES = {
  info: { box: 'banner-info', icon: Info, iconClass: 'text-info', titleClass: 'text-fg' },
  warning: { box: 'banner-warn', icon: TriangleAlert, iconClass: 'text-warn', titleClass: 'text-fg' },
  irreversible: { box: 'banner-danger border-danger/50', icon: OctagonAlert, iconClass: 'text-danger', titleClass: 'text-danger' },
} as const;

const style = computed(() => STYLES[props.variant]);
const heading = computed(() => props.title ?? (props.variant === 'irreversible' ? 'This cannot be undone' : ''));
</script>

<template>
  <div class="banner" :class="style.box" role="note">
    <component :is="style.icon" :size="18" class="mt-0.5 shrink-0" :class="style.iconClass" />
    <div class="min-w-0 flex-1">
      <p v-if="heading" class="font-semibold" :class="style.titleClass">{{ heading }}</p>
      <div v-if="$slots.default" class="text-fg/90" :class="heading ? 'mt-0.5' : ''">
        <slot />
      </div>
      <div v-if="$slots.actions" class="mt-2 flex flex-wrap gap-2">
        <slot name="actions" />
      </div>
    </div>
  </div>
</template>
