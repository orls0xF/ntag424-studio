<script setup lang="ts">
// Step 4 of "Lock forever": the last word before the irreversible change. It
// says what will change, which key opens the tag for the change, and asks for
// the exact confirmation phrase (CONFIRM.lockForever) in a big box.
import { computed, useId } from 'vue';
import { KeyRound, OctagonAlert } from '@lucide/vue';
import { CONFIRM } from '../../../lib/api';
import Explain from '../../../components/Explain.vue';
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
    <RiskNotice variant="irreversible">
      <ul class="mt-1 list-disc space-y-1 pl-5">
        <li v-if="linkUrl">
          Link frozen: <span class="font-mono text-[12px] break-all">{{ linkUrl }}</span><template v-if="secure"> + SUN codes</template>
        </li>
        <li v-else>Current content frozen</li>
        <li>Rules frozen{{ secure ? ', including the SUN layout' : '' }}</li>
        <li>No reset exists</li>
        <li class="text-muted">Reading{{ secure ? ', SUN codes' : '' }} and keys unchanged</li>
      </ul>
    </RiskNotice>

    <!-- Key used for the change -->
    <div class="flex items-start gap-3 rounded-lg border border-line px-4 py-3">
      <KeyRound :size="18" class="mt-px shrink-0 text-muted" />
      <div class="min-w-0 flex-1">
        <template v-if="keyPlan.kind === 'none'">
          <p class="font-medium">No key needed (Change: anyone)</p>
        </template>
        <template v-else-if="keyPlan.kind === 'vault'">
          <p class="font-medium">Uses {{ keyLabel }} from <Explain term="vault">Your keys</Explain></p>
        </template>
        <template v-else-if="keyPlan.kind === 'factory'">
          <p class="font-medium">Uses the <Explain term="factory keys">factory</Explain> Key {{ keyPlan.keyNo }}</p>
        </template>
        <template v-else-if="keyPlan.kind === 'unlock'">
          <p class="font-medium">Needs {{ keyLabel }} from Your keys</p>
          <div class="mt-2"><VaultUnlock boxed /></div>
        </template>
        <template v-else>
          <p class="font-medium text-danger">{{ keyLabel }} not found</p>
          <p class="text-muted">{{ keyPlan.reason }}</p>
        </template>
      </div>
    </div>

    <!-- The big irreversible box -->
    <div class="danger-card p-5">
      <div class="flex items-center gap-2 text-danger">
        <OctagonAlert :size="20" />
        <p class="text-[15px] font-semibold">Lock forever</p>
      </div>
      <label :for="inputId" class="mt-3 block text-[13px]">
        Type
        <span class="mono rounded bg-danger-soft px-1.5 py-0.5 font-semibold text-danger select-all">{{ PHRASE }}</span>
        to confirm
      </label>
      <input
        :id="inputId"
        v-model="typed"
        class="input mono mt-2 h-12 max-w-md text-lg tracking-widest"
        :class="{ invalid: typed.length > 0 && !ok }"
        :placeholder="PHRASE"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
      />
      <p v-if="typed.length > 0 && !ok" class="field-error">Must match exactly</p>
    </div>
  </div>
</template>
