<script setup lang="ts">
// PLACEHOLDER identity inspector (to be replaced by the full one).
// Serial number, model and the genuine-chip check.
import { computed } from 'vue';
import { BadgeCheck, ScanLine } from '@lucide/vue';
import { app, openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { checkGenuine, summary } from '../chipState';
import ActionButton from '../ActionButton.vue';
import Section from './Section.vue';

const v = computed(() => app.tag?.version ?? null);
const genuineText = computed(() => {
  if (summary.checkingGenuine) return 'Checking…';
  if (summary.genuine === 'yes') return 'Yes: the NXP signature is valid.';
  if (summary.genuine === 'no') return 'No: the signature does not match. This may be a copy.';
  return summary.genuineNote ?? 'Not checked yet.';
});
</script>

<template>
  <div>
    <Section title="Details">
      <dl class="dl text-[12.5px]">
        <dt><Explain term="UID">Serial number</Explain></dt>
        <dd class="mono">{{ summary.uid ?? (summary.uidRandom ? 'Hidden (Random ID)' : '–') }}</dd>
        <dt>Model</dt>
        <dd>{{ summary.productName ?? '–' }}</dd>
        <template v-if="v">
          <dt>Made</dt>
          <dd>Week {{ v.productionWeek }} of {{ v.productionYear }}</dd>
          <dt>Memory</dt>
          <dd>{{ v.hwStorageSize === 0x11 ? '416 bytes' : `code ${v.hwStorageSize}` }}</dd>
        </template>
        <dt><Explain term="genuine NXP chip">Genuine</Explain></dt>
        <dd>{{ genuineText }}</dd>
      </dl>
    </Section>
    <Section title="What you can do">
      <div class="space-y-2">
        <ActionButton label="Check it is genuine" description="Reads the chip’s NXP signature. Changes nothing." :icon="BadgeCheck" :needs="summary.uidRandom ? 0 : null" :busy="summary.checkingGenuine" @click="checkGenuine()" />
        <ActionButton label="Read everything in plain words" description="A summary of the whole tag." :icon="ScanLine" @click="openTask('read')" />
      </div>
    </Section>
  </div>
</template>
