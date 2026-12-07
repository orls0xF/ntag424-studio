<script setup lang="ts">
// Side drawers over the chip (app.drawer): "Your keys" (the vault), and the
// command log with the raw command console. They slide in from the right and
// show above a dialog (so a task can send you to your keys and back). They
// start below the top bar, so its toggles (and "Unlocked with") stay in view.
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
      <div v-if="app.drawer" class="scrim fixed inset-x-0 top-12 bottom-0 z-[44]" @mousedown.self="closeDrawer" />
    </Transition>
    <Transition name="drawer">
      <aside
        v-if="app.drawer"
        class="drawer fixed top-12 right-0 bottom-0 z-[45] flex flex-col border-l border-line bg-bg shadow-pop"
        :class="isLog ? 'w-[min(760px,max(60vw,560px),94vw)]' : 'w-[min(440px,94vw)]'"
        role="dialog"
        aria-modal="true"
        :aria-label="isLog ? 'Command log' : 'Your keys'"
      >
        <header class="flex h-16 shrink-0 items-center gap-3 border-b border-line px-5">
          <template v-if="isLog">
            <span class="ic" :class="app.drawer === 'console' ? 'warn' : 'accent'">
              <SquareTerminal v-if="app.drawer === 'console'" :size="17" />
              <ScrollText v-else :size="17" />
            </span>
            <div class="min-w-0">
              <h2 class="text-[15px] font-semibold tracking-tight">{{ app.drawer === 'log' ? 'Command log' : 'Raw console' }}</h2>
              <p class="truncate text-xs text-subtle">
                {{ app.drawer === 'log' ? 'Every message between the app and the tag, in order.' : 'Type commands for the tag yourself. For experts.' }}
              </p>
            </div>
            <div class="flex-1" />
            <div class="seg shrink-0" role="tablist" aria-label="Commands">
              <button role="tab" :aria-selected="app.drawer === 'log'" :aria-pressed="app.drawer === 'log'" @click="openDrawer('log')"><ScrollText :size="13" class="mr-1 inline" /> Log</button>
              <button role="tab" :aria-selected="app.drawer === 'console'" :aria-pressed="app.drawer === 'console'" @click="openDrawer('console')"><SquareTerminal :size="13" class="mr-1 inline" /> Console</button>
            </div>
          </template>
          <template v-else>
            <span class="ic neutral"><Vault :size="17" /></span>
            <div class="min-w-0">
              <h2 class="text-[15px] font-semibold tracking-tight">Your keys</h2>
              <p class="truncate text-xs text-subtle">Your keys file: the keys of your tags, encrypted on this computer.</p>
            </div>
            <div class="flex-1" />
          </template>
          <button type="button" class="btn btn-ghost btn-sm btn-icon -mr-2" aria-label="Close" title="Close (Esc)" @click="closeDrawer"><X :size="16" /></button>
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
.ic {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex-shrink: 0;
  border-radius: 10px;
  color: var(--ac);
  background: color-mix(in srgb, var(--ac) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--ac) 30%, transparent);
}
.ic.accent {
  --ac: var(--c-accent);
}
.ic.warn {
  --ac: var(--c-warn);
}
.ic.neutral {
  --ac: var(--c-muted);
}
.scrim {
  background: rgb(15 20 30 / 0.12);
}
:global(.dark) .scrim {
  background: rgb(0 0 0 / 0.25);
}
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
