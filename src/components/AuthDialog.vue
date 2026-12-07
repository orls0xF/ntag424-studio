<script setup lang="ts">
// Unlock dialog, opened with openAuth(keyNo) (for example by SessionGate in the
// expert tools): the UnlockKey control in a small dialog, which closes once the
// key is unlocked.
import Modal from './Modal.vue';
import { app } from '../state/app';
import UnlockKey from '../chip/UnlockKey.vue';
import { isKeyNo, keyLabel } from '../chip/keys';
</script>

<template>
  <Modal :open="app.authOpen" :title="`Unlock ${keyLabel(app.authKeyNo)}`" subtitle="The tag works with one key at a time." size="sm" @close="app.authOpen = false">
    <UnlockKey v-if="isKeyNo(app.authKeyNo)" :key-no="app.authKeyNo" @unlocked="app.authOpen = false" />
  </Modal>
</template>
