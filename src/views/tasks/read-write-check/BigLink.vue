<script setup lang="ts">
// A link shown large as plain text, with a Copy button next to it.
//
// Props
//   url: string
import { ref } from 'vue';
import { Check, Copy } from '@lucide/vue';
import { copyText } from '../../../lib/clipboard';
import { toast } from '../../../state/toasts';

const props = defineProps<{ url: string }>();
const copied = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;

async function copy() {
  if (await copyText(props.url)) {
    copied.value = true;
    clearTimeout(timer);
    timer = setTimeout(() => (copied.value = false), 1500);
  } else {
    toast('error', 'Copy failed', 'Clipboard unavailable.');
  }
}
</script>

<template>
  <div class="flex w-full items-start gap-3">
    <p class="min-w-0 flex-1 font-mono text-[15px] leading-6 break-all text-fg">{{ url }}</p>
    <button type="button" class="btn btn-sm shrink-0" aria-live="polite" @click="copy">
      <Check v-if="copied" :size="13" class="text-ok" />
      <Copy v-else :size="13" />
      {{ copied ? 'Copied' : 'Copy' }}
    </button>
  </div>
</template>
