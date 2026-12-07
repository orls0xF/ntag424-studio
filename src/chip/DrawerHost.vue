<script setup lang="ts">
// Side drawers over the chip (app.drawer): "Your keys" (the vault), and the
// command log with the raw command console. They slide in from the right and
// show above a dialog (so a task can send you to your keys and back).
// Escape closes them (handled by App.vue).
import { computed, provide } from 'vue';
import { ScrollText, SquareTerminal, Vault, X } from '@lucide/vue';
import { app, closeDrawer, openDrawer } from '../state/app';
import ApduLogPanel from '../components/ApduLogPanel.vue';
import VaultView from '../views/VaultView.vue';
import ConsoleView from '../views/ConsoleView.vue';
import { EMBED } from './embed';

provide(EMBED, { kind: 'drawer', setBusy: () => undefined, close: closeDrawer });

const isLog = computed(() => app.drawer === 'log' || app.drawer === 'console');
</script>

<template>
  <Teleport to="body">
    <Transition name="scrim">
      <div v-if="app.drawer" class="fixed inset-0 z-[44] bg-black/45" @mousedown.self="closeDrawer" />
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="app.drawer"
        class="drawer fixed top-0 right-0 bottom-0 z-[45] flex flex-col border-l border-line bg-bg shadow-pop"
        :class="isLog ? 'w-[min(860px,94vw)]' : 'w-[min(640px,94vw)]'"
        role="dialog"
        aria-modal="true"
        :aria-label="isLog ? 'Command log' : 'Your keys'"
      >
        <header class="flex h-14 shrink-0 items-center gap-3 border-b border-line px-5">
          <template v-if="isLog">
            <div class="seg" role="tablist" aria-label="Commands">
              <button role="tab" :aria-selected="app.drawer === 'log'" :aria-pressed="app.drawer === 'log'" @click="openDrawer('log')"><ScrollText :size="13" class="mr-1 inline" /> Command log</button>
              <button role="tab" :aria-selected="app.drawer === 'console'" :aria-pressed="app.drawer === 'console'" @click="openDrawer('console')"><SquareTerminal :size="13" class="mr-1 inline" /> Raw console</button>
            </div>
            <p class="truncate text-xs text-subtle">{{ app.drawer === 'log' ? 'Every command sent to the tag and its answer.' : 'Send raw commands. For experts.' }}</p>
          </template>
          <template v-else>
            <Vault :size="17" class="text-muted" />
            <div class="min-w-0">
              <h2 class="text-[15px] font-semibold">Your keys</h2>
              <p class="truncate text-xs text-subtle">The keys of your tags, in an encrypted file on this computer.</p>
            </div>
          </template>
          <div class="flex-1" />
          <button type="button" class="btn btn-ghost btn-sm btn-icon" aria-label="Close" title="Close (Esc)" @click="closeDrawer"><X :size="16" /></button>
        </header>
        <div class="min-h-0 flex-1" :class="app.drawer === 'log' ? 'flex flex-col' : 'overflow-y-auto px-5 py-5'">
          <ApduLogPanel v-if="app.drawer === 'log'" embedded class="min-h-0 flex-1" />
          <ConsoleView v-else-if="app.drawer === 'console'" />
          <VaultView v-else />
        </div>
      </aside>
    </Transition>
  </Teleport>
</template>

<style scoped>
.drawer-enter-active,
.drawer-leave-active {
  transition: transform 0.28s cubic-bezier(0.2, 0.9, 0.3, 1);
}
.drawer-enter-from,
.drawer-leave-to {
  transform: translateX(100%);
}
.scrim-enter-active,
.scrim-leave-active {
  transition: opacity 0.2s;
}
.scrim-enter-from,
.scrim-leave-to {
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .drawer-enter-active,
  .drawer-leave-active {
    transition: none;
  }
}
</style>
