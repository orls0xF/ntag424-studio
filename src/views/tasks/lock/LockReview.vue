<script setup lang="ts">
// Step 3 of "Lock forever": exactly what changes, before and after, in plain
// words, with the bytes behind a "Technical details" disclosure.
import { computed } from 'vue';
import { ArrowRight, ChevronRight, KeyRound } from '@lucide/vue';
import type { FileSettings, FileSettingsInput } from '../../../lib/types';
import { settingsToInput } from '../../../lib/fileSettings';
import Explain from '../../../components/Explain.vue';
import SettingsDiff from '../../../components/SettingsDiff.vue';
import { LINK_FILE, plainRows } from './lockPlan';

const props = defineProps<{ current: FileSettings; planned: FileSettingsInput }>();

const rows = computed(() => plainRows(props.current, props.planned));
const before = computed(() => settingsToInput(props.current));
</script>

<template>
  <div class="space-y-4">
    <div class="overflow-hidden rounded-xl border border-line">
      <table class="tbl">
        <thead>
          <tr class="bg-surface-2">
            <th class="w-[34%]">What</th>
            <th>Now</th>
            <th class="w-8" aria-hidden="true" />
            <th>After locking</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in rows" :key="r.what">
            <td class="font-medium">{{ r.what }}</td>
            <td :class="r.changed ? 'text-muted line-through decoration-danger/50' : 'text-muted'">{{ r.before }}</td>
            <td class="text-subtle"><ArrowRight :size="14" /></td>
            <td :class="r.changed ? 'font-semibold text-danger' : ''">
              {{ r.changed ? r.after : 'No change' }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <ul class="max-w-2xl space-y-2 text-[13px]">
      <li>
        <span class="font-semibold">Link:</span> it can never be rewritten, by anyone. Phones keep opening it exactly as today.
      </li>
      <li>
        <span class="font-semibold">
          <Explain text="Who can read and rewrite the link, and how the secure link is built. They are stored on the tag next to the link.">Settings</Explain>:
        </span>
        they can never be changed. Reading and the secure link keep working as they do now.
      </li>
      <li class="flex items-start gap-1.5">
        <KeyRound :size="14" class="mt-0.5 shrink-0 text-muted" />
        <span>
          <span class="font-semibold">Keys:</span> not touched. You can still change them with the
          <Explain term="master key">master key</Explain>. Some people also remove the master key so the keys can never change either; that
          is a separate step and is not part of this guide.
        </span>
      </li>
    </ul>

    <details class="group rounded-lg border border-line">
      <summary class="flex cursor-pointer list-none items-center gap-1.5 px-3 py-2 text-[13px] font-medium text-muted select-none hover:text-fg">
        <ChevronRight :size="14" class="transition-transform group-open:rotate-90" /> Technical details
      </summary>
      <div class="space-y-3 border-t border-line p-3">
        <p class="text-xs text-muted">
          File {{ LINK_FILE }} (the link file). Write, read-write and change access become F (never). Read access, communication mode and all
          SDM (secure link) settings are copied unchanged from the tag. Current settings as read:
          <span class="hex text-fg">{{ current.raw }}</span>
        </p>
        <SettingsDiff :file-no="LINK_FILE" :before="before" :after="planned" />
      </div>
    </details>
  </div>
</template>
