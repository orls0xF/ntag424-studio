<script setup lang="ts">
// Done state of "Lock forever": the tag was read back and holds the locked settings.
// Shows what was locked as it was when the lock was sent (link, serial number),
// not the tag on the reader now, which may be another one.
import SealIcon from '../../../chip/SealIcon.vue';
import { spacedHex } from '../../../lib/hex';

defineProps<{ secure: boolean; linkUrl: string | null; uid: string | null; swapped: boolean }>();
</script>

<template>
  <div class="flex flex-col items-center gap-3 pt-2 pb-5 text-center">
    <div class="flex size-12 items-center justify-center rounded-full bg-danger-soft text-danger">
      <SealIcon :size="26" />
    </div>
    <div>
      <p class="text-[17px] font-semibold">Locked forever</p>
      <p v-if="uid" class="mt-1 text-muted">verified · <span class="mono text-fg">{{ spacedHex(uid) }}</span></p>
      <p v-if="swapped" class="mx-auto mt-1 max-w-lg text-warn">Tag removed since</p>
    </div>
  </div>
  <dl class="info-dl mx-auto max-w-xl">
    <dt>NDEF</dt>
    <dd>frozen <span v-if="linkUrl" class="font-mono text-[12px] break-all text-muted">{{ linkUrl }}</span></dd>
    <dt>W · RW · C</dt>
    <dd><span class="vbadge vbadge-danger"><SealIcon :size="11" /> Never</span></dd>
    <dt>R</dt>
    <dd>unchanged</dd>
    <template v-if="secure"><dt>SDM</dt><dd>on</dd></template>
    <dt>Keys</dt>
    <dd>unchanged</dd>
  </dl>
</template>
