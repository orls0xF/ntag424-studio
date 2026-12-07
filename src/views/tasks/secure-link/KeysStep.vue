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
    <p class="max-w-2xl">
      The tag makes its codes with its <Explain term="keys">keys</Explain>. Your website checks the codes with the same keys. If someone else knows them, they can make
      fake links that pass the check.
    </p>

    <!-- No tag -->
    <div v-if="readiness.state === 'no-tag'" class="banner banner-info">
      <Nfc :size="18" class="mt-0.5 shrink-0 text-info" />
      <p>Place the tag on the reader to continue.</p>
    </div>

    <!-- Not checked yet -->
    <div v-else-if="readiness.state === 'unknown' || readiness.state === 'checking'" class="card">
      <div class="card-body space-y-3">
        <p class="font-semibold">First, check if this tag still has its factory keys</p>
        <p class="text-muted">
          The app tries the factory <Explain term="master key">master key</Explain> once. Nothing on the tag changes. If the tag has its own keys, the check counts as one
          <Explain term="wrong try">wrong try</Explain>.
        </p>
        <button class="btn btn-primary" :disabled="readiness.state === 'checking'" @click="checkKeys">
          <LoaderCircle v-if="readiness.state === 'checking'" :size="14" class="spin" />
          <KeyRound v-else :size="14" />
          Check the keys
        </button>
      </div>
    </div>

    <!-- Factory keys -->
    <template v-else-if="readiness.state === 'factory'">
      <RiskNotice variant="warning" title="This tag still has its factory keys">
        <p>
          Every new tag comes with the same <Explain term="factory keys">factory keys</Explain>, and anyone can find them. With them, anyone could make fake links that
          pass the check, or change your tag. A secure link made with factory keys proves nothing.
        </p>
        <template #actions>
          <button class="btn btn-primary btn-sm" @click="openTask('protect-keys')"><KeyRound :size="13" /> Protect with new keys first</button>
        </template>
      </RiskNotice>
      <label class="flex cursor-pointer items-start gap-2.5 rounded-lg border border-line px-3 py-2.5">
        <input v-model="factoryOk" type="checkbox" class="checkbox mt-0.5" />
        <span>
          <span class="font-medium">I understand, use factory keys for testing</span>
          <span class="block text-xs text-muted">Only for trying things out. Do not give this tag to anyone.</span>
        </span>
      </label>
    </template>

    <!-- Own keys: problems finding them -->
    <RiskNotice v-else-if="readiness.state === 'hidden-uid'" variant="warning" title="This tag hides its serial number">
      <p>
        The app finds your saved keys by the tag’s <Explain term="random UID">serial number</Explain>, and this tag shows a different one at every tap. Use the expert tools of the
        Link file on the chip instead.
      </p>
    </RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'no-vault'" variant="warning" title="Your keys are not on this computer">
      <p>This tag has its own keys, but there is no <Explain term="vault">keys file</Explain> here. Open the file where you saved them.</p>
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
      </template>
    </RiskNotice>

    <div v-else-if="readiness.state === 'vault-locked'" class="card">
      <div class="card-body space-y-3">
        <p class="font-semibold">Unlock Your keys</p>
        <p class="text-muted">This tag has its own keys. The app needs them from <Explain term="vault">Your keys</Explain> to set up the link.</p>
        <VaultUnlock />
      </div>
    </div>

    <RiskNotice v-else-if="readiness.state === 'missing-master'" variant="warning" title="This tag’s master key is not in Your keys">
      <p>
        Without its <Explain term="master key">master key</Explain> the app cannot change this tag. If you saved it in another keys file, open that file in Your keys.
      </p>
      <template #actions>
        <button class="btn btn-sm" @click="openVault()"><Vault :size="13" /> Open Your keys</button>
      </template>
    </RiskNotice>

    <RiskNotice v-else-if="readiness.state === 'missing-link-keys'" variant="warning" title="Two keys the link needs are missing">
      <p>
        Your keys have this tag’s master key, but not the two other keys that make the codes in the link. “Protect with new keys” sets them and saves them for you.
      </p>
      <template #actions>
        <button class="btn btn-primary btn-sm" @click="openTask('protect-keys')"><KeyRound :size="13" /> Protect with new keys</button>
      </template>
    </RiskNotice>

    <!-- Ready -->
    <div v-else-if="readiness.state === 'ready'" class="banner banner-ok">
      <CircleCheck :size="18" class="mt-0.5 shrink-0 text-ok" />
      <div>
        <p class="font-semibold">Your own keys are ready</p>
        <p class="text-muted">This tag has its own keys, and they are saved in Your keys. The app uses them to set up and check the link.</p>
      </div>
    </div>
  </div>
</template>
