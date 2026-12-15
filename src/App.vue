<script setup lang="ts">
// Application shell: the chip screen plus the global overlays (unlock dialog,
// toasts), and the keyboard shortcuts:
//   Escape   closes the drawer, else the dialog over the chip (unless it is busy), else the selection
//   L        opens / closes the command log
//   V        opens / closes "Your keys"
//   ,        opens / closes Settings (browser demo only: the desktop app opens
//            its Settings window from the app menu, Cmd+, / Ctrl+,)
// (letters only when not typing in a field, and without Ctrl/Cmd/Alt). While a
// dialog is busy talking to the tag, none of them does anything: the drawers'
// raw console must not send commands in the middle of a task.
import { onBeforeUnmount, onMounted } from 'vue';
import AuthDialog from './components/AuthDialog.vue';
import ToastHost from './components/ToastHost.vue';
import ChipScreen from './chip/ChipScreen.vue';
import { app, boot, closeDrawer, toggleDrawer } from './state/app';
import { useTagSummary } from './state/summary';
import { installAutoUnlock } from './state/autoUnlock';
import { goHome } from './views/tasks/tasks';
import { MODALS } from './chip/modals';
import { chip, select } from './chip/chipState';
import { isDemo } from './lib/bridge';

// Installs the automatic tag reading (on tag arrival, after every change, reset on removal).
useTagSummary();
// Opens key 0 with the factory key when a tag is placed (Settings: autoUnlockFactory).
installAutoUnlock();

function typing(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  return !!el && (el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName));
}

/** A dialog (e.g. a confirmation of the inspector) is open besides the chip's own dialog host and drawers. */
function otherDialogOpen(): boolean {
  return [...document.querySelectorAll('[role="dialog"][aria-modal="true"]')].some((d) => !d.closest('.modal-host') && !d.classList.contains('drawer'));
}

function onKey(e: KeyboardEvent) {
  if (e.defaultPrevented) return;
  if (e.key === 'Escape') {
    // Nested dialogs (confirmations, the unlock dialog) and popovers handle Escape first and stop it.
    if (app.drawer) {
      closeDrawer();
      e.preventDefault();
    } else if (app.modal) {
      if (!app.modal.busy && MODALS[app.modal.id].frame !== 'self') {
        goHome({ refresh: true });
        e.preventDefault();
      }
    } else if (otherDialogOpen()) {
      // A confirmation or editor dialog over the inspector handles its own Escape.
    } else if (chip.selected) {
      select(null);
    }
    return;
  }
  if (e.metaKey || e.ctrlKey || e.altKey || typing(e.target)) return;
  if (app.modal?.busy) return;
  const k = e.key.toLowerCase();
  if (k === 'l') {
    toggleDrawer(app.drawer === 'console' ? 'console' : 'log');
    e.preventDefault();
  } else if (k === 'v' && !app.modal) {
    toggleDrawer('vault');
    e.preventDefault();
  } else if (k === ',' && isDemo) {
    toggleDrawer('settings');
    e.preventDefault();
  }
}

onMounted(() => {
  document.addEventListener('keydown', onKey);
  void boot();
});
onBeforeUnmount(() => document.removeEventListener('keydown', onKey));
</script>

<template>
  <div class="h-full">
    <ChipScreen />
    <AuthDialog />
    <ToastHost />
  </div>
</template>
