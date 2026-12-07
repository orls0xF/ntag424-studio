<script setup lang="ts">
// Done state of "Lock forever": the tag was read back and holds the locked settings.
// Shows what was locked as it was when the lock was sent (link, serial number),
// not the tag on the reader now, which may be another one.
import { Lock } from '@lucide/vue';
import SummaryRow from '../../../components/SummaryRow.vue';

defineProps<{ secure: boolean; linkUrl: string | null; uid: string | null; swapped: boolean }>();
</script>

<template>
  <div class="flex flex-col items-center gap-3 pt-2 pb-5 text-center">
    <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok">
      <Lock :size="24" />
    </div>
    <div>
      <p class="text-[17px] font-semibold">Locked forever</p>
      <p v-if="uid" class="mt-1 text-muted">Verified · <span class="mono text-fg">{{ uid }}</span></p>
      <p v-if="swapped" class="mx-auto mt-1 max-w-lg text-warn">Tag removed since; this is the locked tag.</p>
    </div>
  </div>
  <div class="divide-y divide-line overflow-hidden rounded-xl border border-line">
    <SummaryRow label="Link" tone="ok" value="Frozen">
      <span v-if="linkUrl" class="font-mono text-[12px] break-all">{{ linkUrl }}</span><span v-if="linkUrl && secure"> + SUN codes</span>
    </SummaryRow>
    <SummaryRow label="Rules" tone="ok" value="Frozen" />
    <SummaryRow label="Reading" tone="ok" value="Unchanged" />
    <SummaryRow v-if="secure" label="Secure link" tone="ok" value="On" />
    <SummaryRow label="Keys" tone="neutral" value="Unchanged" />
  </div>
</template>
