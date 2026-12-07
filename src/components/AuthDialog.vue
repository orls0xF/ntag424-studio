<script setup lang="ts">
// Global authentication dialog (AuthenticateEV2First with a chosen key).
import { ref, watch } from 'vue';
import { LoaderCircle } from '@lucide/vue';
import type { KeyRef } from '../lib/types';
import { app, authenticate } from '../state/app';
import KeyRefPicker from './KeyRefPicker.vue';
import Modal from './Modal.vue';

const keyNo = ref(0);
const key = ref<KeyRef | null>({ kind: 'default' });
const valid = ref(true);
const busy = ref(false);

watch(
  () => app.authOpen,
  (o) => {
    if (o) keyNo.value = app.authKeyNo;
  },
);

async function submit() {
  if (!key.value || !valid.value || busy.value) return;
  busy.value = true;
  try {
    const s = await authenticate(keyNo.value, key.value);
    if (s) app.authOpen = false;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <Modal :open="app.authOpen" title="Authenticate" subtitle="AuthenticateEV2First. Replaces the current session." size="sm" :persistent="busy" @close="app.authOpen = false">
    <form class="space-y-4" @submit.prevent="submit">
      <div>
        <span class="label">Key number</span>
        <div class="seg w-full" role="group" aria-label="Key number">
          <button v-for="n in 5" :key="n" type="button" class="flex-1" :aria-pressed="keyNo === n - 1" @click="keyNo = n - 1">Key {{ n - 1 }}</button>
        </div>
      </div>
      <KeyRefPicker :key="keyNo" v-model="key" v-model:valid="valid" :key-no="keyNo" label="Key value" id-prefix="auth" />
      <p class="help">A failed authentication increments the tag's failed-auth counter when it is enabled.</p>
      <button type="submit" class="hidden" tabindex="-1" aria-hidden="true" />
    </form>
    <template #footer>
      <button class="btn" :disabled="busy" @click="app.authOpen = false">Cancel</button>
      <button class="btn btn-primary" :disabled="!valid || !key || busy" @click="submit">
        <LoaderCircle v-if="busy" :size="14" class="spin" /> Authenticate
      </button>
    </template>
  </Modal>
</template>
