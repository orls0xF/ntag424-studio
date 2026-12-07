<script setup lang="ts">
// PLACEHOLDER tap counter inspector (to be replaced by the full one).
import { computed } from 'vue';
import { RefreshCw, SearchCheck } from '@lucide/vue';
import { openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { readTapCounter, summary } from '../chipState';
import ActionButton from '../ActionButton.vue';
import Section from './Section.vue';

const sdm = computed(() => (summary.files[2].settings?.sdmEnabled ? summary.files[2].settings?.sdm ?? null : null));
</script>

<template>
  <div>
    <Section title="Tap counter">
      <p class="text-[12.5px] text-muted">
        The tag adds one each time its link is read, so a website can spot an old <Explain term="tap counter">link that is reused</Explain>.
      </p>
      <p class="mt-2 text-[22px] font-semibold tabular-nums">{{ summary.counter ?? '–' }}</p>
      <p v-if="!sdm" class="text-[12.5px] text-muted">Off: it works only with a secure link.</p>
    </Section>
    <Section title="What you can do">
      <div class="space-y-2">
        <ActionButton label="Read tap counter" description="Reads the number without counting a tap." :icon="RefreshCw" :needs="sdm ? sdm.ctrRet : null" :disabled-reason="sdm ? null : 'The tap counter is off'" trace-id="counter:read" @click="readTapCounter()" />
        <ActionButton label="Check a link" description="Is a link from a tap real and new?" :icon="SearchCheck" :needs-tag="false" @click="openTask('check-link')" />
      </div>
    </Section>
  </div>
</template>
