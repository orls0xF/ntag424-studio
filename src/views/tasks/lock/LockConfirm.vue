<script setup lang="ts">
// Step 4 of "Lock forever": ONE warning line, the key used for the change,
// and the exact confirmation phrase (CONFIRM.lockForever).
import { computed, useId } from 'vue';
import KeyMark from '../../../chip/KeyMark.vue';
import { CONFIRM } from '../../../lib/api';
import RiskNotice from '../../../components/RiskNotice.vue';
import VaultUnlock from '../../../components/VaultUnlock.vue';
import { keyName, type KeyPlan } from './lockPlan';

const props = defineProps<{ keyPlan: KeyPlan; linkUrl: string | null; secure: boolean }>();
const typed = defineModel<string>({ required: true });

const PHRASE = CONFIRM.lockForever;
const ok = computed(() => typed.value === PHRASE);
const inputId = `lock-phrase-${useId()}`;
const keyLabel = computed(() => ('keyNo' in props.keyPlan ? keyName(props.keyPlan.keyNo) : ''));
</script>

<template>
  <div class="space-y-4">
    <RiskNotice variant="irreversible">File 02 · NDEF frozen: content, access rights{{ secure ? ', SDM layout' : '' }}</RiskNotice>
    <p v-if="linkUrl" class="font-mono text-[12px] break-all text-muted">{{ linkUrl }}<template v-if="secure"> + p= c=</template></p>

    <!-- Key used for the change -->
    <div class="flex items-start gap-2">
      <KeyMark v-if="'keyNo' in keyPlan" :key-no="keyPlan.keyNo" :length="28" class="mt-1" />
      <div class="min-w-0 flex-1">
        <p v-if="keyPlan.kind === 'none'">No key (C: Anyone)</p>
        <p v-else-if="keyPlan.kind === 'vault'">{{ keyLabel }} · Your keys</p>
        <p v-else-if="keyPlan.kind === 'factory'">Key {{ keyPlan.keyNo }} · factory</p>
        <template v-else-if="keyPlan.kind === 'unlock'">
          <p>{{ keyLabel }} · Your keys</p>
          <div class="mt-2"><VaultUnlock /></div>
        </template>
        <template v-else>
          <p class="text-danger">{{ keyLabel }} not found</p>
          <p class="text-muted">{{ keyPlan.reason }}</p>
        </template>
      </div>
    </div>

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
