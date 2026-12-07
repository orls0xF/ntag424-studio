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
          The link
          <span class="font-mono text-[12px] break-all">{{ linkUrl }}</span>
          <template v-if="secure"> (with its changing code)</template>
          can never be rewritten, by anyone, including you.
        </li>
        <li v-else>What is on the tag now can never be rewritten, by anyone, including you.</li>
        <li>The tag’s settings can never be changed again{{ secure ? ', so the secure link stays exactly as it is' : '' }}.</li>
        <li>There is no reset, no factory restore and no workaround. Not even the chip maker can undo it.</li>
        <li class="text-muted">Phones keep reading the link{{ secure ? ', and the secure link keeps changing at every tap' : '' }}. The keys are not touched.</li>
      </ul>
    </RiskNotice>

    <!-- Key used for the change -->
    <div class="flex items-start gap-3 rounded-lg border border-line px-4 py-3">
      <KeyRound :size="18" class="mt-px shrink-0 text-muted" />
      <div class="min-w-0 flex-1">
        <template v-if="keyPlan.kind === 'none'">
          <p class="font-medium">No key is needed</p>
          <p class="text-muted">This tag lets anyone change its settings, so it can be locked without a key.</p>
        </template>
        <template v-else-if="keyPlan.kind === 'vault'">
          <p class="font-medium">The app will use {{ keyLabel }} from <Explain term="vault">Your keys file</Explain></p>
          <p class="text-muted">The tag only accepts this change from someone who knows it.</p>
        </template>
        <template v-else-if="keyPlan.kind === 'factory'">
          <p class="font-medium">The app will use the factory {{ keyPlan.keyNo === 0 ? 'master key' : `key ${keyPlan.keyNo}` }}</p>
          <p class="text-muted">This tag still has its <Explain term="factory keys">factory keys</Explain>.</p>
        </template>
        <template v-else-if="keyPlan.kind === 'unlock'">
          <p class="font-medium">The app needs {{ keyLabel }} from your keys</p>
          <div class="mt-2"><VaultUnlock boxed reason="The tag only accepts this change from someone who knows the key." /></div>
        </template>
        <template v-else>
          <p class="font-medium text-danger">The app cannot find {{ keyLabel }} for this tag</p>
          <p class="text-muted">{{ keyPlan.reason }}</p>
        </template>
      </div>
    </div>

    <!-- The big irreversible box -->
    <div class="danger-card p-5">
      <div class="flex items-center gap-2 text-danger">
        <OctagonAlert :size="20" />
        <p class="text-[15px] font-semibold">Lock this tag forever</p>
      </div>
      <label :for="inputId" class="mt-3 block text-[13px]">
        To confirm, type
        <span class="mono rounded bg-danger-soft px-1.5 py-0.5 font-semibold text-danger select-all">{{ PHRASE }}</span>
        exactly as shown, then press “Lock forever”.
      </label>
      <input
        :id="inputId"
        v-model="typed"
        class="input mono mt-2 h-12 max-w-md text-lg tracking-widest"
        :class="{ invalid: typed.length > 0 && !ok }"
        placeholder="Type the words above"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
      />
      <p v-if="typed.length > 0 && !ok" class="field-error">Type the words exactly, in capital letters.</p>
    </div>
  </div>
</template>
