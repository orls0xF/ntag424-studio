<script setup lang="ts">
// Step 2 of "Set up a secure link": the tag's keys must be your own and saved
// in "Your keys". With factory keys the user can still go on, for testing only,
// after ticking an explicit checkbox.
//
// Props
//   readiness:  KeysReadiness   from useKeysReadiness()
//   factoryOk:  boolean         v-model: "I understand, use factory keys for testing"
import { CircleCheck, KeyRound, LoaderCircle, Nfc, Vault } from '@lucide/vue';
import Explain from '../../../components/Explain.vue';
import RiskNotice from '../../../components/RiskNotice.vue';
import { openVault } from '../../../state/app';
import { useTagSummary } from '../../../state/summary';
import { openTask } from '../tasks';
import type { KeysReadiness } from './keys';
import VaultUnlock from '../../../components/VaultUnlock.vue';

defineProps<{ readiness: KeysReadiness }>();
const factoryOk = defineModel<boolean>('factoryOk', { required: true });

const { checkKeys } = useTagSummary();
</script>

<template>
  <div class="space-y-4">
    <!-- No tag -->
    <div v-if="readiness.state === 'no-tag'" class="banner banner-info">
      <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
      <p>Place the tag on the reader.</p>
    </div>

    <!-- Not checked yet -->
    <div v-else-if="readiness.state === 'unknown' || readiness.state === 'checking'" class="card">
      <div class="card-body space-y-3">
        <p class="font-semibold">Keys not checked</p>
        <p class="text-muted">Tries the factory <Explain term="master key">master key</Explain> once. Changes nothing.</p>
        <button class="btn btn-primary" :disabled="readiness.state === 'checking'" @click="checkKeys">
          <LoaderCircle v-if="readiness.state === 'checking'" :size="14" class="spin" />
          <KeyRound v-else :size="14" />
          Check keys
        </button>
      </div>
    </div>

    <!-- Factory keys -->
    <template v-else-if="readiness.state === 'factory'">
      <RiskNotice variant="warning" title="Factory keys">
        <p>Links made with <Explain term="factory keys">factory keys</Explain> can be forged.</p>
        <template #actions>
          <button class="btn btn-primary btn-sm" @click="openTask('protect-keys')"><KeyRound :size="13" /> Replace keys first</button>
        </template>
      </RiskNotice>
      <label class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-line px-3 py-2.5">
        <input v-model="factoryOk" type="checkbox" class="checkbox mt-0.5" />
        <span>
          <span class="font-medium">Use factory keys (test only)</span>
        </span>
      </label>
    </template>

    <!-- Own keys: problems finding them -->
    <RiskNotice v-else-if="readiness.state === 'hidden-uid'" variant="warning" title="Random ID: saved keys not found">
      <p>Use the Link file expert tools.</p>
    </RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'no-vault'" variant="warning" title="No keys file on this computer">
      <p>Open the <Explain term="vault">keys file</Explain> with this tag's keys.</p>
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
      </template>
    </RiskNotice>

    <div v-else-if="readiness.state === 'vault-locked'" class="card">
      <div class="card-body space-y-3">
        <p class="font-semibold">Unlock Your keys</p>
        <VaultUnlock />
      </div>
    </div>

    <RiskNotice v-else-if="readiness.state === 'missing-master'" variant="warning" title="Key 0 not in Your keys">
      <p>Open the keys file that has it.</p>
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
      </template>
    </RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'missing-link-keys'" variant="warning" title="Key 1 or Key 2 not in Your keys">
      <p>Replace keys to set and save them.</p>
      <template #actions>
        <button class="btn btn-primary btn-sm" @click="openTask('protect-keys')"><KeyRound :size="13" /> Replace keys</button>
      </template>
    </RiskNotice>

    <!-- Ready -->
    <div v-else-if="readiness.state === 'ready'" class="banner banner-ok">
      <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
      <div>
        <p class="font-semibold">Own keys ready (from Your keys)</p>
      </div>
    </div>
  </div>
</template>
