<script setup lang="ts">
// LinkText: a secure link in monospace, with its two codes (PICCData, SDMMAC)
// highlighted in the colour of the key that makes each, the same colours as on
// the chip. The codes are found by their shape, so any parameter names or a
// path placement work. Placeholder codes (all zeros, read while a key is
// unlocked) are shown as {PICC} and {MAC}. Any other link is shown as is.
//
// Props
//   url:      string
//   piccKey?: number   key that makes PICCData (default: the Set up SDM recipe's, Key 1)
//   macKey?:  number   key that makes SDMMAC (default: the Set up SDM recipe's, Key 2)
import { computed } from 'vue';
import { keyColor, keyInk, keyShort } from '../../../chip/keys';
import { linkCodeSpans } from '../../../lib/secureLink';

const props = withDefaults(defineProps<{ url: string; piccKey?: number; macKey?: number }>(), { piccKey: 1, macKey: 2 });

/** A template with {PICC} / {MAC} tokens: the tokens tinted like the codes. */
const tokenParts = computed(() =>
  /\{(PICC|MAC)\}/.test(props.url) ? props.url.split(/(\{PICC\}|\{MAC\})/).filter(Boolean).map((t) => ({ t, k: t === '{PICC}' ? props.piccKey : t === '{MAC}' ? props.macKey : null })) : null,
);
const parts = computed(() => {
  if (tokenParts.value) return null;
  const s = linkCodeSpans(props.url);
  if (!s) return null;
  const u = props.url;
  const p = u.slice(...s.picc);
  const c = u.slice(...s.mac);
  const zeros = /^0+$/.test(p) && /^0+$/.test(c);
  return { head: u.slice(0, s.picc[0]), p: zeros ? '{PICC}' : p, mid: u.slice(s.picc[1], s.mac[0]), c: zeros ? '{MAC}' : c, tail: u.slice(s.mac[1]) };
});
function tint(k: number) {
  return { color: keyInk(k), background: `color-mix(in srgb, ${keyColor(k)} 14%, transparent)` };
}
</script>

<template>
  <span class="font-mono text-[12.5px] leading-5 break-all">
    <template v-if="parts"
      >{{ parts.head }}<span class="rounded-sm" :style="tint(piccKey)" :title="`PICCData · ${keyShort(piccKey)}`">{{ parts.p }}</span>{{ parts.mid
      }}<span class="rounded-sm" :style="tint(macKey)" :title="`SDMMAC · ${keyShort(macKey)}`">{{ parts.c }}</span>{{ parts.tail }}</template
    >
    <template v-else-if="tokenParts"
      ><template v-for="(x, i) in tokenParts" :key="i"
        ><span v-if="x.k !== null" class="rounded-sm" :style="tint(x.k)">{{ x.t }}</span
        ><template v-else>{{ x.t }}</template></template
      ></template
    >
    <template v-else>{{ url }}</template>
  </span>
</template>
