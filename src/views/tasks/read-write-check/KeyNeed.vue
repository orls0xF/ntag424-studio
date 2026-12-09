<script setup lang="ts">
// One key a guided task needs: what for (W, C, PICC, MAC …), which key (a
// choice when several keys grant it, e.g. W or RW) and where its value comes
// from (KeySource: Unlocked, Known value, Your keys, factory, paste).
//
// Props
//   name:          string     radio group name
//   role:          string     what the key is for, e.g. "W", "C", "PICC"
//   keys:          number[]   key numbers that would do (first = default)
//   tagUid:        string | null
//   offerSession?: boolean    offer the key unlocked now (default true; false for offline checks)
// Model
//   v-model:keyNo  number     the key chosen among `keys`
//   v-model        KeyChoice | null
import { watch } from 'vue';
import KeyMark from '../../../chip/KeyMark.vue';
import { keyShort } from '../../../chip/keys';
import { app } from '../../../state/app';
import { knownKey } from '../../../state/knownKeys';
import { keyStates } from '../../../chip/chipState';
import KeySource from './KeySource.vue';
import type { KeyChoice } from './keyChoice';

const props = withDefaults(defineProps<{ name: string; role: string; keys: number[]; tagUid: string | null; offerSession?: boolean }>(), { offerSession: true });
const keyNo = defineModel<number>('keyNo', { required: true });
const model = defineModel<KeyChoice | null>({ default: null });

// Keep the chosen key among the ones that would do; prefer one that needs nothing
// more from the user: the unlocked one, then one whose value is known.
watch(
  () => props.keys.join(','),
  () => {
    const s = app.session?.keyNo;
    if (s !== undefined && props.keys.includes(s)) keyNo.value = s;
    else {
      const k = props.keys.find((n) => knownKey(n) || keyStates.value[n] === 'factory');
      if (k !== undefined) keyNo.value = k;
      else if (!props.keys.includes(keyNo.value)) keyNo.value = props.keys[0] ?? 0;
    }
  },
  { immediate: true },
);
</script>

<template>
  <div class="space-y-2">
    <div class="flex flex-wrap items-center gap-2">
      <span class="w-12 shrink-0 font-semibold">{{ role }}</span>
      <div v-if="keys.length > 1" class="seg" role="group" :aria-label="`${role} key`">
        <button v-for="k in keys" :key="k" type="button" :aria-pressed="keyNo === k" class="inline-flex items-center gap-1.5" @click="keyNo = k">
          <KeyMark :key-no="k" :length="22" /> {{ keyShort(k) }}
        </button>
      </div>
      <span v-else class="inline-flex items-center gap-1.5"><KeyMark :key-no="keyNo" :length="24" /> {{ keyShort(keyNo) }}</span>
    </div>
    <KeySource
      :key="keyNo"
      v-model="model"
      :name="`${name}-${keyNo}`"
      :tag-uid="tagUid"
      :key-no="keyNo"
      :offer-session="offerSession"
      offer-known
      :initial="app.vault?.unlocked && app.vaultEntries.some((e) => e.uid === tagUid && e.keys.some((k) => k.keyNo === keyNo && k.status !== 'retired')) ? 'vault' : 'factory'"
    />
  </div>
</template>
