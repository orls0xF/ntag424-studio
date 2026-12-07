<script setup lang="ts">
// Done state of "Lock forever": the tag was read back and holds the locked settings.
import { Lock } from '@lucide/vue';
import Explain from '../../../components/Explain.vue';
import SummaryRow from '../../../components/SummaryRow.vue';

defineProps<{ secure: boolean; linkUrl: string | null }>();
</script>

<template>
  <div class="flex flex-col items-center gap-3 pt-2 pb-5 text-center">
    <div class="flex size-12 items-center justify-center rounded-full bg-ok-soft text-ok">
      <Lock :size="24" />
    </div>
    <div>
      <p class="text-[17px] font-semibold">Locked forever</p>
      <p class="mx-auto mt-1 max-w-lg text-muted">
        The app read the tag again and confirmed it: nobody can rewrite the link or change the settings of this tag, ever again.
      </p>
    </div>
  </div>
  <div class="divide-y divide-line overflow-hidden rounded-xl border border-line">
    <SummaryRow label="Link" tone="ok" value="Can never be rewritten">
      <span v-if="linkUrl" class="font-mono text-[12px] break-all">{{ linkUrl }}</span><span v-if="linkUrl && secure"> plus a code that changes at every tap</span>
    </SummaryRow>
    <SummaryRow label="Settings" tone="ok" value="Can never be changed">Who can read the link and how it is built are now fixed.</SummaryRow>
    <SummaryRow label="Reading" tone="ok" value="Works as before">Phones keep opening the link with a tap.</SummaryRow>
    <SummaryRow v-if="secure" label="Secure link" tone="ok" value="Still on">
      It keeps changing at every tap, and you can check it with <Explain term="vault">your keys</Explain>.
    </SummaryRow>
    <SummaryRow label="Keys" tone="neutral" value="Not touched">
      You can still change them with the <Explain term="master key">master key</Explain>.
    </SummaryRow>
  </div>
</template>
