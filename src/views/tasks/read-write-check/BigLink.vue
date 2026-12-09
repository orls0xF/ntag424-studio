<script setup lang="ts">
// A link shown large as plain text, with a Copy button next to it.
//
// Props
//   url:   string
//   parts: the link split into text and SDM codes (coloured by the key that makes them), optional
import { ref } from 'vue';
import { Check, Copy } from '@lucide/vue';
import { copyText } from '../../../lib/clipboard';
import { toast } from '../../../state/toasts';
import type { LinkPart } from '../../../chip/content';
import { keyInk, keyShort } from '../../../chip/keys';

const props = defineProps<{ url: string; parts?: LinkPart[] | null }>();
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
    <p class="min-w-0 flex-1 font-mono text-[15px] leading-6 break-all text-fg">
      <template v-if="parts"
        ><template v-for="(p, i) in parts" :key="i"
          ><span v-if="p.kind === 'text'">{{ p.value }}</span
          ><span v-else :style="{ color: p.key !== null ? keyInk(p.key) : 'var(--access-free-ink)' }" :title="p.key !== null ? keyShort(p.key) : undefined">{{ p.value }}</span></template
        ></template
      ><template v-else>{{ url }}</template>
    </p>
    <button type="button" class="btn btn-sm shrink-0" aria-live="polite" @click="copy">
      <Check v-if="copied" :size="13" class="text-ok" />
      <Copy v-else :size="13" />
      {{ copied ? 'Copied' : 'Copy' }}
    </button>
  </div>
</template>
