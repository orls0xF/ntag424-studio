<script setup lang="ts">
// WizardShell: a step-by-step frame for guided tasks. It draws the stepper,
// the current step's title and one-line explanation, the step's slot, a
// plain-language error area and the Back / Continue buttons. It does not move
// between steps by itself: the parent owns `step` and decides when to advance
// (often after an async call), so every step can validate or talk to the tag.
//
// Props
//   steps:          WizardStep[]   { id: string; title: string; description?: string }; `id` is also the slot name
//   step:           number         index of the current step (use v-model:step)
//   canContinue?:   boolean        Continue enabled (default true)
//   busy?:          boolean        shows a spinner on Continue and disables both buttons (default false)
//   continueLabel?: string         label of the Continue button (default 'Continue')
//   danger?:        boolean        red Continue button, for the step that makes an irreversible change (default false)
//   canGoBack?:     boolean        show Back on steps after the first (default true)
//   error?:         string | null  plain-language error shown above the buttons, hidden in the Done state (use plainError() from lib/plainErrors)
//   done?:          boolean        final "Done" state: every step is marked done and the `done` slot is shown (default false)
//   doneTitle?:     string         heading of the Done state (default 'All done')
//   doneText?:      string         one line under it
// Events
//   continue(step)   Continue pressed (or Enter, when allowed) on step `step`
//   back(step)       Back pressed on step `step`; it is followed by update:step(step - 1)
//   update:step(n)   for v-model:step (emitted only by Back; Continue never changes the step)
//   dismiss-error    the error's close button was pressed
//   finish           "Close" pressed in the Done state (the shell then calls goHome({ refresh: true }): back to the chip, tag re-read)
// Slots
//   <step id>        content of each step, e.g. <template #url>…</template> for { id: 'url' }
//   done             content of the Done state (default: a check mark, doneTitle and doneText)
//   done-actions     extra buttons next to "Close" in the Done state
//   footer-start     extra content at the left of the button row (e.g. a secondary action)
// Keyboard
//   Enter continues when canContinue && !busy && !done, unless focus is in a textarea, a button, a link
//   or a select, or a dialog is open.
// Inside a dialog over the chip, `busy` also keeps the dialog from being closed.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { ArrowLeft, Check, CircleAlert, CircleCheck, LoaderCircle, X } from '@lucide/vue';
import { goHome } from '../../views/tasks/tasks';
import { useEmbed } from '../../chip/embed';

/** One wizard step. */
export interface WizardStep {
  id: string;
  title: string;
  description?: string;
}

const props = withDefaults(
  defineProps<{
    steps: WizardStep[];
    step: number;
    canContinue?: boolean;
    busy?: boolean;
    continueLabel?: string;
    danger?: boolean;
    canGoBack?: boolean;
    error?: string | null;
    done?: boolean;
    doneTitle?: string;
    doneText?: string;
  }>(),
  {
    canContinue: true,
    busy: false,
    continueLabel: 'Continue',
    danger: false,
    canGoBack: true,
    error: null,
    done: false,
    doneTitle: 'All done',
    doneText: '',
  },
);
const emit = defineEmits<{
  continue: [step: number];
  back: [step: number];
  'update:step': [step: number];
  'dismiss-error': [];
  finish: [];
}>();

const root = ref<HTMLElement | null>(null);
const embed = useEmbed();
watch(
  () => props.busy,
  (b) => embed?.setBusy(b),
  { immediate: true },
);
onBeforeUnmount(() => embed?.setBusy(false));
const current = computed(() => props.steps[Math.min(Math.max(props.step, 0), props.steps.length - 1)]);
const showBack = computed(() => props.canGoBack && props.step > 0 && !props.done);

function state(i: number): 'done' | 'current' | 'upcoming' {
  if (props.done || i < props.step) return 'done';
  return i === props.step ? 'current' : 'upcoming';
}

function next() {
  if (!props.canContinue || props.busy || props.done) return;
  emit('continue', props.step);
}
function back() {
  if (props.busy || props.step <= 0) return;
  emit('back', props.step);
  emit('update:step', props.step - 1);
}
function finish() {
  emit('finish');
  goHome({ refresh: true });
}

const SKIP = 'textarea, button, a, select, [contenteditable="true"], [role="dialog"]';
function onKey(e: KeyboardEvent) {
  if (e.key !== 'Enter' || e.defaultPrevented || e.isComposing || e.shiftKey || e.altKey || e.metaKey || e.ctrlKey) return;
  const t = e.target as HTMLElement | null;
  if (!t || !root.value) return;
  const inside = t === document.body || root.value.contains(t);
  if (!inside) return;
  const skip = t.closest(SKIP);
  if (skip && !(skip.getAttribute('role') === 'dialog' && skip.contains(root.value))) return;
  // Another dialog open over this one (the dialog that holds the wizard itself does not count).
  if ([...document.querySelectorAll('[role="dialog"][aria-modal="true"]')].some((d) => !d.contains(root.value))) return;
  e.preventDefault();
  next();
}
onMounted(() => document.addEventListener('keydown', onKey));
onBeforeUnmount(() => document.removeEventListener('keydown', onKey));
</script>

<template>
  <div ref="root" class="card">
    <!-- Stepper -->
    <ol class="flex items-center gap-2 border-b border-line px-5 py-4" aria-label="Steps">
      <li v-for="(s, i) in steps" :key="s.id" class="flex min-w-0 items-center gap-2" :class="i < steps.length - 1 ? 'flex-1' : ''" :aria-current="state(i) === 'current' ? 'step' : undefined">
        <span
          class="flex size-7 shrink-0 items-center justify-center rounded-full border text-xs font-semibold transition-colors"
          :class="{
            'border-transparent bg-ok text-white dark:text-bg': state(i) === 'done',
            'border-transparent bg-accent text-accent-fg': state(i) === 'current',
            'border-line-strong text-subtle': state(i) === 'upcoming',
          }"
        >
          <Check v-if="state(i) === 'done'" :size="14" :stroke-width="3" />
          <template v-else>{{ i + 1 }}</template>
        </span>
        <span class="truncate text-[13px]" :class="state(i) === 'current' ? 'font-semibold text-fg' : state(i) === 'done' ? 'text-muted' : 'text-subtle'">
          {{ s.title }}
          <span class="sr-only">({{ state(i) }})</span>
        </span>
        <span v-if="i < steps.length - 1" class="mx-1 h-px min-w-4 flex-1" :class="i < step || done ? 'bg-ok/60' : 'bg-line'" aria-hidden="true" />
      </li>
    </ol>

    <!-- Body -->
    <div class="px-5 py-5">
      <template v-if="done">
        <slot name="done">
          <div class="flex flex-col items-center gap-3 py-6 text-center">
            <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok">
              <CircleCheck :size="26" />
            </div>
            <div>
              <p class="text-[15px] font-semibold">{{ doneTitle }}</p>
              <p v-if="doneText" class="mx-auto mt-1 max-w-lg text-muted">{{ doneText }}</p>
            </div>
          </div>
        </slot>
      </template>
      <template v-else-if="current">
        <header class="mb-4">
          <p class="section-label">Step {{ step + 1 }} of {{ steps.length }}</p>
          <h2 class="mt-1 text-[17px] font-semibold tracking-tight">{{ current.title }}</h2>
          <p v-if="current.description" class="mt-1 max-w-2xl text-muted">{{ current.description }}</p>
        </header>
        <slot :name="current.id" />
      </template>
    </div>

    <!-- Error -->
    <div v-if="error && !done" class="px-5 pb-4">
      <div class="banner banner-danger" role="alert">
        <CircleAlert :size="18" class="mt-0.5 shrink-0 text-danger" />
        <p class="min-w-0 flex-1">{{ error }}</p>
        <button type="button" class="btn btn-ghost btn-sm btn-icon -my-1 -mr-2" aria-label="Dismiss the error" @click="emit('dismiss-error')">
          <X :size="14" />
        </button>
      </div>
    </div>

    <!-- Buttons -->
    <footer class="flex items-center gap-2 border-t border-line px-5 py-3">
      <slot name="footer-start" />
      <div class="flex-1" />
      <template v-if="done">
        <slot name="done-actions" />
        <button type="button" class="btn btn-primary" @click="finish">Close</button>
      </template>
      <template v-else>
        <button v-if="showBack" type="button" class="btn" :disabled="busy" @click="back"><ArrowLeft :size="14" /> Back</button>
        <button type="button" class="btn" :class="danger ? 'btn-danger' : 'btn-primary'" :disabled="!canContinue || busy" @click="next">
          <LoaderCircle v-if="busy" :size="14" class="spin" />
          {{ continueLabel }}
        </button>
      </template>
    </footer>
  </div>
</template>
