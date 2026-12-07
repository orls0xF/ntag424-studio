<script setup lang="ts">
// SUN / SDM: template builder and offline verifier.
import { watch } from 'vue';
import { app } from '../state/app';
import PageHeader from '../components/PageHeader.vue';
import SunBuilder from './sun/SunBuilder.vue';
import SunVerifier from './sun/SunVerifier.vue';
import { sunTab } from './sun/shared';

watch(
  () => app.verifyUrl,
  (u) => {
    if (u) sunTab.value = 'verifier';
  },
  { immediate: true },
);
</script>

<template>
  <div>
    <PageHeader title="SUN / SDM" subtitle="Build a Secure Unique NFC link template for file 02, apply it to the tag, and verify links offline.">
      <div class="seg" role="tablist" aria-label="SUN tools">
        <button role="tab" :aria-pressed="sunTab === 'builder'" :aria-selected="sunTab === 'builder'" @click="sunTab = 'builder'">Template builder</button>
        <button role="tab" :aria-pressed="sunTab === 'verifier'" :aria-selected="sunTab === 'verifier'" @click="sunTab = 'verifier'">Verifier</button>
      </div>
    </PageHeader>
    <KeepAlive>
      <SunBuilder v-if="sunTab === 'builder'" />
      <SunVerifier v-else />
    </KeepAlive>
  </div>
</template>
