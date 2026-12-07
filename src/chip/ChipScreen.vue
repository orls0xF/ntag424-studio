<script setup lang="ts">
// The whole app: one screen that shows the chip. A slim top bar, the chip
// drawing (ChipCanvas) with the key traces over it, the inspector at the right,
// dialogs over the chip (ModalHost) and side drawers (DrawerHost).
import { onMounted, ref } from 'vue';
import TopBar from './TopBar.vue';
import ChipCanvas from './ChipCanvas.vue';
import Inspector from './Inspector.vue';
import TraceLayer from './TraceLayer.vue';
import ModalHost from './ModalHost.vue';
import DrawerHost from './DrawerHost.vue';
import { installChip } from './chipState';

const root = ref<HTMLElement | null>(null);
onMounted(installChip);
</script>

<template>
  <div ref="root" class="chip-screen cx-motion flex h-full flex-col overflow-clip">
    <TopBar />
    <div class="flex min-h-0 flex-1">
      <main class="cx-board min-w-0 flex-1 overflow-auto" aria-label="The chip">
        <ChipCanvas />
      </main>
      <Inspector class="w-[360px] shrink-0 min-[1700px]:w-[400px]" />
    </div>
    <TraceLayer :root="root" />
    <ModalHost />
    <DrawerHost />
  </div>
</template>
