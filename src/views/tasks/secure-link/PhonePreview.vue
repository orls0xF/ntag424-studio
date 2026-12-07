<script setup lang="ts">
// PhonePreview: a small phone-like frame showing the link a phone opens after
// a tap, with the codes highlighted. Purely visual.
//
// Props
//   url:    string   the link (a secure link has its p and c codes highlighted)
//   label?: string   small caption above the link (default "After a tap, the phone opens")
import { Nfc } from '@lucide/vue';
import LinkText from './LinkText.vue';

withDefaults(defineProps<{ url: string; label?: string }>(), { label: 'After a tap, the phone opens' });
</script>

<template>
  <figure class="w-full max-w-[300px] rounded-[26px] border-2 border-line-strong bg-surface-2 p-2.5 shadow-sm">
    <div class="mx-auto mb-2 h-1.5 w-14 rounded-full bg-line-strong" aria-hidden="true" />
    <div class="rounded-[18px] border border-line bg-surface p-3">
      <figcaption class="mb-2 flex items-center gap-1.5 text-[11px] font-medium text-subtle">
        <Nfc :size="13" /> {{ label }}
      </figcaption>
      <div class="rounded-lg bg-surface-2 px-2.5 py-2">
        <LinkText :url="url" />
      </div>
    </div>
  </figure>
</template>
