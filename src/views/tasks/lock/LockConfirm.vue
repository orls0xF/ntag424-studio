<script setup lang="ts">
// Step 4 of "Lock forever": ONE warning line, the key used for the change
// (the C key: unlocked, known, Your keys, factory or pasted), and the exact
// confirmation phrase (CONFIRM.lockForever).
import { computed, useId } from 'vue';
import { CONFIRM } from '../../../lib/api';
import RiskNotice from '../../../components/RiskNotice.vue';
import { tagUid } from '../../../state/app';
import KeyNeed from '../read-write-check/KeyNeed.vue';
import type { KeyChoice } from '../read-write-check/keyChoice';

const props = defineProps<{ changeKey: number | null; linkUrl: string | null; secure: boolean }>();
const typed = defineModel<string>({ required: true });
const choice = defineModel<KeyChoice | null>('choice', { default: null });

const PHRASE = CONFIRM.lockForever;
const ok = computed(() => typed.value === PHRASE);
const inputId = `lock-phrase-${useId()}`;
const keys = computed(() => (props.changeKey === null ? [] : [props.changeKey]));
const keyNo = computed({ get: () => props.changeKey ?? 0, set: () => undefined });
</script>

<template>
  <div class="space-y-4">
    <RiskNotice variant="irreversible">File 02 · NDEF frozen: content, access rights{{ secure ? ', SDM layout' : '' }}</RiskNotice>
    <p v-if="linkUrl" class="font-mono text-[12px] break-all text-muted">{{ linkUrl }}</p>

    <!-- Key used for the change -->
    <p v-if="changeKey === null" class="text-muted">C: Anyone · no key</p>
    <KeyNeed v-else v-model="choice" v-model:key-no="keyNo" name="lock-key" role="C" :keys="keys" :tag-uid="tagUid" />

    <div>
      <label :for="inputId" class="label">
        Type <span class="mono rounded bg-danger-soft px-1.5 py-0.5 font-semibold text-danger select-all">{{ PHRASE }}</span>
      </label>
      <input
        :id="inputId"
        v-model="typed"
        class="input mono h-11 max-w-md text-lg tracking-widest"
        :class="{ invalid: typed.length > 0 && !ok }"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
      />
      <p v-if="typed.length > 0 && !ok" class="field-error">Must match exactly</p>
    </div>
  </div>
</template>
