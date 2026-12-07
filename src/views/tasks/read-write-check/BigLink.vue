<script setup lang="ts">
// A link shown large; clicking it copies it to the clipboard.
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
    toast('error', 'Could not copy', 'The clipboard is not available.');
  }
}
</script>

<template>
  <button
    type="button"
    class="group flex w-full cursor-pointer items-start gap-3 rounded-xl border border-line bg-surface-2 px-4 py-3 text-left transition-colors hover:border-accent/60"
    :title="copied ? 'Copied' : 'Click to copy'"
    @click="copy"
  >
    <span class="min-w-0 flex-1 font-mono text-[15px] leading-6 break-all text-fg">{{ url }}</span>
    <span class="flex shrink-0 items-center gap-1 pt-0.5 text-xs" :class="copied ? 'text-ok' : 'text-muted group-hover:text-accent'" aria-live="polite">
      <Check v-if="copied" :size="14" />
      <Copy v-else :size="14" />
      {{ copied ? 'Copied' : 'Copy' }}
    </span>
  </button>
</template>
