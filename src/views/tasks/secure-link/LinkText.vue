<script setup lang="ts">
// LinkText: a secure link in monospace, with its two codes highlighted in the
// colour of the key that makes each (p = scrambled tag data, c = signature),
// the same colours as on the chip. Placeholder codes (all zeros, read while a
// key is unlocked) are not shown as zeros: the address is shown with a note.
// Any other link is shown as is.
//
// Props
//   url:      string
//   piccKey?: number   key that makes p= (default: the secure-link wizard's, Key 1)
//   macKey?:  number   key that makes c= (default: the secure-link wizard's, Key 2)
import { computed } from 'vue';
import { keyColor, keyInk, keyShort } from '../../../chip/keys';
import { LINK_KEYS } from './secureLink';

const props = withDefaults(defineProps<{ url: string; piccKey?: number; macKey?: number }>(), { piccKey: LINK_KEYS.picc, macKey: LINK_KEYS.mac });

const CODES = /^(.*[?&]p=)([0-9A-Fa-f]+)(&c=)([0-9A-Fa-f]+)(.*)$/;

const parts = computed(() => {
  const m = CODES.exec(props.url);
  if (!m) return null;
  return { head: m[1], base: m[1].replace(/[?&]p=$/, ''), p: m[2], mid: m[3], c: m[4], tail: m[5], placeholder: /^0+$/.test(m[2]) && /^0+$/.test(m[4]) };
});
function tint(k: number) {
  return { color: keyInk(k), background: `color-mix(in srgb, ${keyColor(k)} 14%, transparent)` };
}
</script>

<template>
  <span class="font-mono text-[12.5px] leading-5 break-all">
    <template v-if="parts && parts.placeholder">{{ parts.base }}<span class="font-sans text-muted"> (with its changing codes: the tag fills them in at every tap)</span></template>
    <template v-else-if="parts"
      >{{ parts.head }}<span class="rounded-sm" :style="tint(piccKey)" :title="`Hidden tag ID and count, made with ${keyShort(piccKey)}`">{{ parts.p }}</span>{{ parts.mid
      }}<span class="rounded-sm" :style="tint(macKey)" :title="`Signature, made with ${keyShort(macKey)}`">{{ parts.c }}</span>{{ parts.tail }}</template
    >
    <template v-else>{{ url }}</template>
  </span>
</template>
