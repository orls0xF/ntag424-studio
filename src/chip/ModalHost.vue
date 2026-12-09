<script setup lang="ts">
// Shows the dialog over the chip (app.modal, opened with openTask(id, props)):
// a guided task or an expert tool from ./modals.ts. Closing it (Close, the X,
// Escape) goes back to the chip and reads the tag again. While the content is
// talking to the tag (WizardShell `busy`), the dialog cannot be closed.
// Escape is handled by the app shell (App.vue); this component only draws.
import { computed, nextTick, provide, ref, watch } from 'vue';
import { X } from '@lucide/vue';
import { app } from '../state/app';
import { goHome } from '../views/tasks/tasks';
import { EMBED } from './embed';
import { MODALS } from './modals';

const def = computed(() => (app.modal ? MODALS[app.modal.id] : null));
/** Props of the dialog's component. */
const props = computed<Record<string, unknown>>(() => app.modal?.props ?? {});
const panel = ref<HTMLElement | null>(null);
/** 'self' dialogs reset on their `open` watcher: open them one tick after mounting. */
const selfOpen = ref(false);

provide(EMBED, {
  kind: 'modal',
  setBusy(b: boolean) {
    if (app.modal) app.modal.busy = b;
  },
  close: () => goHome({ refresh: true }),
});

watch(
  () => app.taskRun,
  async () => {
    selfOpen.value = false;
    if (!app.modal) return;
    await nextTick();
    if (def.value?.frame === 'self') selfOpen.value = true;
    else {
      // The first field of the task (its view may still be loading), else its main button, else Close.
      const field = () => panel.value?.querySelector<HTMLElement>('input:not([disabled]):not([type=checkbox]):not([type=radio]), textarea:not([disabled])');
      for (let i = 0; i < 10 && !field(); i++) await new Promise((r) => requestAnimationFrame(r));
      (field() ?? panel.value?.querySelector<HTMLElement>('.btn-primary:not([disabled])') ?? panel.value?.querySelector<HTMLElement>('button:not([disabled])'))?.focus({ preventScroll: true });
    }
  },
);

function close() {
  if (app.modal?.busy) return;
  goHome({ refresh: true });
}
</script>

<template>
  <template v-if="app.modal && def">
    <component :is="def.component" v-if="def.frame === 'self'" :key="app.taskRun" v-bind="props" :open="selfOpen" @close="close" />
    <Teleport v-else to="body">
      <Transition appear enter-active-class="transition duration-200 ease-out" enter-from-class="opacity-0" leave-active-class="transition duration-150" leave-to-class="opacity-0">
        <div class="modal-host fixed inset-0 z-40 flex items-start justify-center overflow-y-auto bg-black/60 p-6 pt-[5vh]">
          <div
            ref="panel"
            role="dialog"
            aria-modal="true"
            :aria-label="def.frame === 'tool' && def.title ? def.title(props) : 'Guided task'"
            class="panel w-full max-w-4xl rounded-2xl border border-line bg-bg shadow-pop"
          >
            <template v-if="def.frame === 'tool'">
              <header class="flex items-start justify-between gap-4 px-6 pt-5 pb-3">
                <div class="min-w-0">
                  <h1 class="text-lg font-semibold tracking-tight">{{ def.title?.(props) }}</h1>
                  <p v-if="def.subtitle" class="mt-1 max-w-2xl text-muted">{{ def.subtitle }}</p>
                </div>
                <button type="button" class="btn btn-ghost btn-sm btn-icon -mr-2" :disabled="app.modal.busy" aria-label="Close" title="Close" @click="close">
                  <X :size="16" />
                </button>
              </header>
              <div class="px-6 pb-6">
                <component :is="def.component" :key="app.taskRun" v-bind="props" />
              </div>
            </template>
            <component :is="def.component" v-else :key="app.taskRun" v-bind="props" />
          </div>
        </div>
      </Transition>
    </Teleport>
  </template>
</template>

<style scoped>
.panel {
  animation: rise 0.28s cubic-bezier(0.2, 0.9, 0.3, 1);
}
@keyframes rise {
  from {
    transform: translateY(10px) scale(0.985);
  }
}
@media (prefers-reduced-motion: reduce) {
  .panel {
    animation: none;
  }
}
</style>
