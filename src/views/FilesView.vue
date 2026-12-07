<script setup lang="ts">
// Files: one tab per standard file (01 CC, 02 NDEF, 03 proprietary).
import { ref } from 'vue';
import { CreditCard } from '@lucide/vue';
import { cardReady } from '../state/app';
import EmptyState from '../components/EmptyState.vue';
import PageHeader from '../components/PageHeader.vue';
import FilePanel from './files/FilePanel.vue';

const FILES = [
  { no: 1, name: 'CC', desc: 'Capability Container' },
  { no: 2, name: 'NDEF', desc: 'NDEF message' },
  { no: 3, name: 'Proprietary', desc: '128-byte data file' },
];
const fileNo = ref(2);
</script>

<template>
  <div>
    <PageHeader title="Files" subtitle="Decoded settings, hex viewer, data writer and ChangeFileSettings editor for each standard file." />
    <div class="mb-5 flex gap-2" role="tablist" aria-label="Files">
      <button
        v-for="f in FILES"
        :key="f.no"
        role="tab"
        :aria-selected="fileNo === f.no"
        class="flex cursor-pointer items-center gap-3 rounded-xl border px-4 py-2.5 text-left transition-colors"
        :class="fileNo === f.no ? 'border-accent bg-accent-soft' : 'border-line bg-surface hover:border-line-strong'"
        @click="fileNo = f.no"
      >
        <span class="mono text-[15px] font-semibold" :class="fileNo === f.no ? 'text-accent' : ''">0{{ f.no }}</span>
        <span>
          <span class="block font-medium">{{ f.name }}</span>
          <span class="block text-xs text-subtle">{{ f.desc }}</span>
        </span>
      </button>
    </div>
    <EmptyState v-if="!cardReady" :icon="CreditCard" title="No tag on the reader" text="Place an NTAG 424 DNA on the reader to read its files." />
    <KeepAlive v-else>
      <FilePanel :key="fileNo" :file-no="fileNo" />
    </KeepAlive>
  </div>
</template>
