<script setup lang="ts">
// Accessible modal dialog: teleported to <body>, closes on Escape and backdrop
// click (unless `persistent`), focuses the first field when opened and keeps
// Tab focus inside the dialog.
import { nextTick, onBeforeUnmount, ref, watch } from 'vue';
import { X } from '@lucide/vue';

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    subtitle?: string;
    size?: 'sm' | 'md' | 'lg' | 'xl';
    tone?: 'default' | 'danger';
    persistent?: boolean;
  }>(),
  { size: 'md', tone: 'default', persistent: false, subtitle: '' },
);
const emit = defineEmits<{ close: [] }>();

const panel = ref<HTMLElement | null>(null);
let previousFocus: HTMLElement | null = null;

const FOCUSABLE = 'input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), [tabindex]:not([tabindex="-1"])';

function focusables(): HTMLElement[] {
  return panel.value ? Array.from(panel.value.querySelectorAll<HTMLElement>(FOCUSABLE)) : [];
}

function onKey(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key === 'Escape') {
    // Escape belongs to this dialog: it never reaches what is behind it (the
    // app shell would otherwise close the dialog or the inspector underneath),
    // also while the dialog is busy and cannot be closed.
    e.stopPropagation();
    e.preventDefault();
    if (!props.persistent) emit('close');
  } else if (e.key === 'Tab') {
    const f = focusables();
    if (!f.length) return;
    const first = f[0];
    const last = f[f.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
}

watch(
  () => props.open,
  async (o) => {
    if (o) {
      previousFocus = document.activeElement as HTMLElement | null;
      document.addEventListener('keydown', onKey, true);
      await nextTick();
      const auto = panel.value?.querySelector<HTMLElement>('[autofocus]');
      const target = auto ?? panel.value?.querySelector<HTMLElement>('input:not([disabled]), select:not([disabled]), textarea:not([disabled])') ?? focusables()[0];
      target?.focus();
    } else {
      document.removeEventListener('keydown', onKey, true);
      previousFocus?.focus?.();
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => document.removeEventListener('keydown', onKey, true));

const widths = { sm: 'max-w-md', md: 'max-w-xl', lg: 'max-w-3xl', xl: 'max-w-5xl' } as const;
</script>

<template>
  <Teleport to="body">
    <Transition
      enter-active-class="transition duration-150 ease-out"
      enter-from-class="opacity-0"
      leave-active-class="transition duration-100 ease-in"
      leave-to-class="opacity-0"
    >
      <div v-if="open" class="fixed inset-0 z-50 flex items-start justify-center overflow-y-auto bg-black/60 p-6 pt-[8vh]" @mousedown.self="!persistent && emit('close')">
        <div
          ref="panel"
          role="dialog"
          aria-modal="true"
          :aria-label="title"
          class="w-full rounded-xl border bg-surface shadow-pop"
          :class="[widths[size], tone === 'danger' ? 'border-danger/50' : 'border-line']"
        >
          <div class="flex items-start justify-between gap-4 border-b border-line px-5 py-4" :class="tone === 'danger' ? 'bg-danger-soft/60 rounded-t-xl' : ''">
            <div class="min-w-0">
              <h2 class="text-[15px] font-semibold" :class="tone === 'danger' ? 'text-danger' : 'text-fg'">{{ title }}</h2>
              <p v-if="subtitle" class="mt-0.5 text-xs text-muted">{{ subtitle }}</p>
            </div>
            <button v-if="!persistent" class="btn btn-ghost btn-sm btn-icon -mr-1" aria-label="Close" @click="emit('close')">
              <X :size="16" />
            </button>
          </div>
          <div class="max-h-[70vh] overflow-y-auto px-5 py-4">
            <slot />
          </div>
          <div v-if="$slots.footer" class="flex items-center justify-end gap-2 rounded-b-xl border-t border-line-strong bg-surface-2 px-5 py-3">
            <slot name="footer" />
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
