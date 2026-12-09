<script setup lang="ts">
// Step 2 of "Set up a secure link": the tag's keys must be your own and saved
// in "Your keys". With factory keys the user can still go on, for testing only,
// after ticking an explicit checkbox.
//
// Props
//   readiness:  KeysReadiness   from useKeysReadiness()
//   factoryOk:  boolean         v-model: "I understand, use factory keys for testing"
import { CircleCheck, LoaderCircle, Nfc, RefreshCcw, Vault } from '@lucide/vue';
import KeyMark from '../../../chip/KeyMark.vue';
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
    <p v-if="readiness.state === 'no-tag'" class="banner"><Nfc :size="16" class="mt-0.5 shrink-0 text-muted" /> No tag</p>

    <!-- Not checked yet -->
    <template v-else-if="readiness.state === 'unknown' || readiness.state === 'checking'">
      <dl class="info-dl">
        <dt>Key 0</dt>
        <dd>unknown · Check = one factory try, read-only</dd>
      </dl>
      <button class="btn btn-primary" :disabled="readiness.state === 'checking'" @click="checkKeys">
        <LoaderCircle v-if="readiness.state === 'checking'" :size="14" class="spin" />
        <KeyMark v-else :key-no="0" :length="28" />
        Check
      </button>
    </template>

    <!-- Factory keys -->
    <template v-else-if="readiness.state === 'factory'">
      <RiskNotice variant="warning" title="Factory keys">PICC / MAC can be forged
        <template #actions>
          <button class="btn btn-sm" @click="openTask('protect-keys')"><RefreshCcw :size="13" /> Replace all keys</button>
        </template>
      </RiskNotice>
      <label class="flex cursor-pointer items-center gap-2">
        <input v-model="factoryOk" type="checkbox" class="checkbox" />
        <span>Use factory keys (test)</span>
      </label>
    </template>

    <!-- Own keys: problems finding them -->
    <RiskNotice v-else-if="readiness.state === 'hidden-uid'" variant="warning" title="Random ID: UID hidden">use File 02 expert</RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'no-vault'" variant="warning" title="No keys file">
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Your keys</button>
      </template>
    </RiskNotice>

    <VaultUnlock v-else-if="readiness.state === 'vault-locked'" />

    <RiskNotice v-else-if="readiness.state === 'missing-master'" variant="warning" title="Key 0 not in Your keys">
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Your keys</button>
      </template>
    </RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'missing-link-keys'" variant="warning" title="Key 1 or Key 2 not in Your keys">
      <template #actions>
        <button class="btn btn-sm" @click="openTask('protect-keys')"><RefreshCcw :size="13" /> Replace all keys</button>
      </template>
    </RiskNotice>

    <p v-else-if="readiness.state === 'ready'" class="banner banner-ok font-semibold"><CircleCheck :size="16" class="mt-0.5 shrink-0" /> Own keys · Your keys</p>
  </div>
</template>
