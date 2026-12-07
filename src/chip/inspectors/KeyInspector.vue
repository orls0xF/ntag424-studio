<script setup lang="ts">
// PLACEHOLDER key inspector (to be replaced by the full one; keep the props).
// What is known about the key, the unlock control, what the key opens, and
// the key actions.
//
// Props
//   keyNo: 0..4
import { computed } from 'vue';
import { KeyRound, RefreshCcw } from '@lucide/vue';
import { openTask } from '../../state/app';
import Explain from '../../components/Explain.vue';
import { hoverKey, keyOpens, keyStates, type KeyNo } from '../chipState';
import { keyColor, keyInk } from '../keys';
import ActionButton from '../ActionButton.vue';
import KeyGlyph from '../KeyGlyph.vue';
import UnlockKey from '../UnlockKey.vue';
import Section from './Section.vue';

const props = defineProps<{ keyNo: KeyNo }>();
const state = computed(() => keyStates.value[props.keyNo]);
const opens = computed(() => keyOpens.value[props.keyNo]);
const stateText = computed(() => {
  switch (state.value) {
    case 'factory':
      return 'Still the factory key: anyone could use it.';
    case 'custom':
      return 'Your own key: the tag refuses the factory key here.';
    case 'checking':
      return 'Checking…';
    default:
      return 'Not checked yet. Unlocking it tells you which key it is.';
  }
});
</script>

<template>
  <div>
    <Section title="This key">
      <div class="flex items-center gap-4" @mouseenter="hoverKey(keyNo)" @mouseleave="hoverKey(null)">
        <KeyGlyph :key-no="keyNo" :state="state" :height="64" />
        <div class="min-w-0">
          <p class="text-[13px] font-semibold" :style="{ color: keyInk(keyNo) }">
            <template v-if="state === 'factory'"><Explain term="factory keys">Factory key</Explain></template>
            <template v-else-if="state === 'custom'">Your own key</template>
            <template v-else>Not checked</template>
          </p>
          <p class="text-[12.5px] text-muted">{{ stateText }}</p>
        </div>
      </div>
    </Section>

    <Section title="Unlock">
      <UnlockKey :key-no="keyNo" />
    </Section>

    <Section title="What it opens">
      <ul v-if="opens.length" class="space-y-1.5">
        <li v-for="o in opens" :key="o.id" class="opens cx-dimmable flex items-center gap-2 rounded-md px-1.5 py-1 text-[12.5px]" :data-opens="String(keyNo)" :style="{ '--hit-color': keyColor(keyNo) }">
          <span class="size-1.5 shrink-0 rounded-full" :style="{ background: keyColor(keyNo) }" />
          {{ o.label }}
        </li>
      </ul>
      <p v-else class="text-[12.5px] text-muted">Nothing on this tag needs this key.</p>
    </Section>

    <Section title="What you can do">
      <div class="space-y-2">
        <ActionButton label="Replace this key" description="Put a new secret key in this slot, saved first in your keys." :icon="RefreshCcw" :needs="0" :asks-for-key="true" trace-id="keys:replace" @click="openTask('change-key', { initialSlot: keyNo })" />
        <ActionButton label="Protect with new keys" description="Replace all five keys with new random keys." :icon="KeyRound" :needs="0" :asks-for-key="true" @click="openTask('protect-keys')" />
      </div>
    </Section>
  </div>
</template>
