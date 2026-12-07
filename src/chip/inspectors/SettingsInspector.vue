<script setup lang="ts">
// PLACEHOLDER chip settings inspector (to be replaced by the full one).
import { Settings2 } from '@lucide/vue';
import { openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { summary } from '../chipState';
import ActionButton from '../ActionButton.vue';
import Section from './Section.vue';
</script>

<template>
  <div>
    <Section title="Settings">
      <dl class="dl text-[12.5px]">
        <dt><Explain term="random UID">Random ID</Explain></dt>
        <dd>{{ summary.uidRandom ? 'On (forever)' : 'Off' }}</dd>
        <dt>LRP mode</dt>
        <dd>{{ summary.aesConfirmed ? 'Off' : 'Not known yet' }}</dd>
        <dt><Explain term="wrong try">Failed-try limit</Explain></dt>
        <dd>The tag does not tell</dd>
      </dl>
    </Section>
    <Section title="What you can do">
      <ActionButton label="Change chip settings" description="Some of these can never be undone." :icon="Settings2" :needs="0" danger trace-id="settings:change" @click="openTask('chip-config')" />
    </Section>
  </div>
</template>
