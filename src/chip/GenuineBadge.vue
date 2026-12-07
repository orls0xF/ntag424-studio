<script setup lang="ts">
// Result of the originality signature check (NXP ECC signature over the UID):
// "Genuine" once it checked out, "Not genuine" when it did not, otherwise a
// dashed "Unchecked". A "?" names the originality signature.
import { computed } from 'vue';
import { BadgeCheck, LoaderCircle, ShieldQuestion, ShieldX } from '@lucide/vue';
import Explain from '../components/Explain.vue';
import { summary } from './chipState';
import { TERMS } from './terms';

const state = computed(() => (summary.checkingGenuine ? 'checking' : summary.genuine));
</script>

<template>
  <span class="inline-flex items-center gap-1.5" @click.stop>
    <span v-if="state === 'yes'" class="badge ok" title="Originality signature valid"><BadgeCheck :size="13" :stroke-width="2.4" /> Genuine</span>
    <span v-else-if="state === 'no'" class="badge bad" title="Originality signature invalid"><ShieldX :size="13" /> Not genuine</span>
    <span v-else-if="state === 'checking'" class="badge"><LoaderCircle :size="12" class="spin" /> Checking…</span>
    <span v-else class="badge dashed" title="Originality signature not checked"><ShieldQuestion :size="13" /> Unchecked</span>
    <Explain :title="TERMS.signature.title" :text="TERMS.signature.text" />
  </span>
</template>

<style scoped>
.badge {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 22px;
  padding: 0 8px;
  border-radius: 5px;
  font-size: 11.5px;
  font-weight: 650;
  color: var(--c-muted);
  border: 1px solid var(--region-border-hover);
  white-space: nowrap;
}
.badge.dashed {
  border-style: dashed;
}
.badge.ok {
  color: var(--access-free-ink);
  border-color: color-mix(in srgb, var(--access-free) 50%, transparent);
  background: color-mix(in srgb, var(--access-free) 10%, transparent);
}
.badge.bad {
  color: var(--access-never-ink);
  border-color: color-mix(in srgb, var(--access-never) 50%, transparent);
  background: color-mix(in srgb, var(--access-never) 10%, transparent);
}
</style>
