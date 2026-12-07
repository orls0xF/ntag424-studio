<script setup lang="ts">
// One line of the "Before you lock" checklist: a status icon, what is checked,
// its current state, why it matters (when not done), actions that fix it, and
// an explicit "continue anyway" checkbox.
//
// Props
//   title:     string      what is checked ("Keys are protected")
//   status:    ItemStatus  ok | fail | todo | busy
//   value?:    string      the current state in a few words
//   skipLabel: string      label of the "continue anyway" checkbox
// Model
//   skip       boolean     the user chose to continue without this item
// Slots
//   default    why it matters (shown when the item is not done)
//   done       optional line shown when the item is done
//   actions    buttons that fix or check the item
import { computed, useId } from 'vue';
import { CircleCheck, CircleDashed, LoaderCircle, TriangleAlert } from '@lucide/vue';
import type { ItemStatus } from './checklist';

const props = defineProps<{ title: string; status: ItemStatus; value?: string; skipLabel: string }>();
const skip = defineModel<boolean>('skip', { default: false });

const ICON = { ok: CircleCheck, fail: TriangleAlert, todo: CircleDashed, busy: LoaderCircle } as const;
const COLOR = { ok: 'text-ok', fail: 'text-warn', todo: 'text-subtle', busy: 'text-muted spin' } as const;
const SR = { ok: 'Done', fail: 'Needs attention', todo: 'Not checked yet', busy: 'Checking' } as const;

const open = computed(() => props.status !== 'ok');
const uid = `lock-skip-${useId()}`;
</script>

<template>
  <li class="flex items-start gap-3 px-4 py-3.5" :class="open && skip ? 'bg-surface-2/60' : ''">
    <component :is="ICON[status]" :size="18" class="mt-px shrink-0" :class="COLOR[status]" aria-hidden="true" />
    <div class="min-w-0 flex-1">
      <p class="font-semibold">
        <span class="sr-only">{{ SR[status] }}:</span>
        {{ title }}
        <span v-if="value" class="ml-1 font-normal text-muted">· {{ value }}</span>
      </p>
      <div v-if="!open && $slots.done" class="mt-0.5 text-muted"><slot name="done" /></div>
      <div v-if="open && $slots.default" class="mt-0.5 max-w-2xl text-muted"><slot /></div>
      <div v-if="$slots.actions" class="mt-2 flex flex-wrap items-center gap-2"><slot name="actions" /></div>
      <label v-if="open && status !== 'busy'" :for="uid" class="mt-2.5 flex w-fit cursor-pointer items-center gap-2 text-[13px]">
        <input :id="uid" v-model="skip" type="checkbox" class="checkbox" />
        <span :class="skip ? 'text-fg' : 'text-muted'">{{ skipLabel }}</span>
      </label>
    </div>
  </li>
</template>
