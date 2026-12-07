<script setup lang="ts">
// PLACEHOLDER file inspector (to be replaced by the full one; keep the props).
// Shows the rules in plain words, the content, and the actions on the file,
// each enabled only when the key it needs is unlocked (ActionButton).
//
// Props
//   fileNo: 1 | 2 | 3
import { computed } from 'vue';
import { FilePen, Link, Lock, SearchCheck, Settings2, ShieldCheck } from '@lucide/vue';
import { FREE, NEVER } from '../../lib/fileSettings';
import { openTask } from '../../state/app';
import { chip, fileViews, type FileNo } from '../chipState';
import { RIGHTS, RIGHT_LABELS, accessInk, accessLabel } from '../keys';
import ActionButton from '../ActionButton.vue';
import PermissionBadge from '../PermissionBadge.vue';
import LinkTiles from '../LinkTiles.vue';
import Section from './Section.vue';

const props = defineProps<{ fileNo: FileNo }>();
const view = computed(() => fileViews.value[props.fileNo]);
const change = computed(() => view.value.rights.change);

function sentence(c: number | null): string {
  if (c === null) return 'not read yet';
  if (c === FREE) return 'anyone, no key needed';
  if (c === NEVER) return 'nobody, ever';
  return `only with ${accessLabel(c)}`;
}
</script>

<template>
  <div>
    <Section title="Who may do what">
      <ul class="space-y-2">
        <li v-for="r in RIGHTS" :key="r" class="flex items-center gap-3">
          <span class="w-[92px] shrink-0"><PermissionBadge :right="r" :cond="view.rights[r]" :file-no="fileNo" size="sm" class="w-full" /></span>
          <span class="text-[12.5px] text-muted">{{ RIGHT_LABELS[r].long }}: <span class="font-medium" :style="view.rights[r] !== null ? { color: accessInk(view.rights[r]!) } : undefined">{{ sentence(view.rights[r]) }}</span></span>
        </li>
      </ul>
      <p class="mt-3 text-[12px] text-subtle">Anyone can read these rules: they are not secret. Size: {{ view.size ?? '?' }} bytes.</p>
    </Section>

    <Section title="Content">
      <template v-if="view.contentState === 'open' && view.content">
        <p v-if="chip.view[fileNo] === 'hex'" class="hex rounded-lg bg-surface-2 p-2.5 text-muted">{{ view.content.hex }}</p>
        <LinkTiles v-else-if="view.content.parts" :parts="view.content.parts" :template="view.content.template" />
        <dl v-else-if="view.content.facts.length" class="dl text-[12.5px]">
          <template v-for="f in view.content.facts" :key="f.label"><dt>{{ f.label }}</dt><dd>{{ f.value }}</dd></template>
        </dl>
        <p v-else class="text-[13px] break-words whitespace-pre-wrap">{{ view.content.text }}</p>
      </template>
      <p v-else-if="view.contentState === 'locked'" class="text-[12.5px] text-muted">Reading it needs {{ view.readWho }}. Unlock that key to see what is inside.</p>
      <p v-else-if="view.contentState === 'never'" class="text-[12.5px] text-muted">Nobody can ever read this file.</p>
      <p v-else class="text-[12.5px] text-muted">{{ view.snapshot.dataNote ?? 'Reading…' }}</p>
    </Section>

    <Section title="What you can do">
      <div class="space-y-2">
        <template v-if="fileNo === 2">
          <ActionButton label="Write a simple link" description="A web address a phone opens with a tap." :icon="Link" :needs="view.writeConds" :asks-for-key="true" trace-id="file:2:action-write" @click="openTask('write-link')" />
          <ActionButton label="Set up a secure link" description="A link that changes at every tap." :icon="ShieldCheck" :needs="change" :asks-for-key="true" @click="openTask('secure-link')" />
          <ActionButton label="Lock forever" description="Nobody can ever change the link again." :icon="Lock" :needs="change" :asks-for-key="true" danger @click="openTask('lock-forever')" />
          <ActionButton label="Check a link" description="Is a link from a tap real and new?" :icon="SearchCheck" :needs-tag="false" @click="openTask('check-link')" />
        </template>
        <ActionButton label="Edit content" description="Change the bytes of this file." :icon="FilePen" :needs="view.writeConds" @click="openTask('file-expert', { fileNo })" />
        <ActionButton label="Change rules" description="Who may read, write and change this file." :icon="Settings2" :needs="change" @click="openTask('file-expert', { fileNo })" />
      </div>
    </Section>
  </div>
</template>
