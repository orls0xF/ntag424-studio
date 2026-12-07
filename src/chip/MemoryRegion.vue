<script setup lang="ts">
// FILES: the chip's three files (see FileDrawer.vue).
import Region from './Region.vue';
import FileDrawer from './FileDrawer.vue';
import { FILE_NUMBERS } from '../state/summary';

defineProps<{ compact?: boolean }>();
</script>

<template>
  <Region caption="Files" class="flex flex-col">
    <div class="flex flex-1 flex-col justify-start gap-2.5">
      <FileDrawer v-for="n in FILE_NUMBERS" :key="n" :file-no="n" :compact="compact" />
    </div>
  </Region>
</template>
