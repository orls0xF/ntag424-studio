<script setup lang="ts">
// Icon button that copies a value (or the result of a getter) to the clipboard.
import { ref } from 'vue';
import { Check, Copy } from '@lucide/vue';
import { copyText } from '../lib/clipboard';
import { toast } from '../state/toasts';

const props = withDefaults(
  defineProps<{ value?: string; getter?: (() => Promise<string | null | undefined>) | null; label?: string; size?: 'sm' | 'md' }>(),
  { value: '', getter: null, label: 'Copy', size: 'sm' },
);
const done = ref(false);

async function copy() {
  const text = props.getter ? await props.getter() : props.value;
  if (!text) return;
  if (await copyText(text)) {
    done.value = true;
    setTimeout(() => (done.value = false), 1200);
  } else {
    toast('error', 'Copy failed', 'The clipboard is not available.');
  }
}
</script>

<template>
  <button type="button" class="btn btn-ghost btn-icon" :class="size === 'sm' ? 'btn-sm' : ''" :title="label" :aria-label="label" @click.stop="copy">
    <Check v-if="done" :size="14" class="text-ok" />
    <Copy v-else :size="14" />
  </button>
</template>
