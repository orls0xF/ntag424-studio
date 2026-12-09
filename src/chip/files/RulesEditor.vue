<script setup lang="ts">
// Changes the four access rights of a file, in the ACTIONS zone of the file
// inspector: one coloured select per right (Anyone, Key 0..4, Never), and a
// before / after list with short warnings. Saving asks for
// confirmation; an irreversible change (Change rules = Never) or letting anyone
// change the rules needs the exact phrase from api.ts CONFIRM, which the Rust
// core checks again. The link and the secure-link layout are kept as they are.
// The change runs inside holdTag(); the chip is read again afterwards on its own.
//
// Props
//   fileNo:   1 | 2 | 3
//   preset?:  'lock-forever'   start with Write, Read & write and Change rules set to Never
// Events
//   done     the new rules were saved
//   cancel   the user closed the editor
import { computed, ref, watch } from 'vue';
import { ArrowRight, Info, LoaderCircle, RotateCcw, Settings2, TriangleAlert, X } from '@lucide/vue';
import * as api from '../../lib/api';
import type { AccessCond, AccessRights, CommMode } from '../../lib/types';
import { NEVER } from '../../lib/fileSettings';
import { plainError } from '../../lib/plainErrors';
import { call } from '../../state/app';
import { toast } from '../../state/toasts';
import ConfirmDialog from '../../components/ConfirmDialog.vue';
import { activeKey, canDo, fileViews, holdTag, keyStates, type FileNo } from '../chipState';
import { RIGHTS, accessColor, accessInk, accessLabel } from '../keys';
import { RIGHT_NAME, RIGHT_SHORT, fileName } from '../panel/names';
import AccessPicker from './AccessPicker.vue';
import { changeLine, planRuleChange, withRules } from './rules';

const props = withDefaults(defineProps<{ fileNo: FileNo; preset?: 'lock-forever' }>(), { preset: undefined });
const emit = defineEmits<{ done: []; cancel: [] }>();

const view = computed(() => fileViews.value[props.fileNo]);
const fs = computed(() => view.value.settings);

function fresh(): AccessRights | null {
  const s = fs.value;
  if (!s) return null;
  const a = { ...s.access };
  if (props.preset === 'lock-forever') {
    a.write = NEVER;
    a.readWrite = NEVER;
    a.change = NEVER;
  }
  return a;
}
const draft = ref<AccessRights | null>(fresh());
/** Communication mode of the file (Plain / MAC / Full), sent with the rules. */
const mode = ref<CommMode | null>(fs.value?.commMode ?? null);
const MODES: { id: CommMode; label: string }[] = [
  { id: 'plain', label: 'Plain' },
  { id: 'mac', label: 'MAC' },
  { id: 'full', label: 'Full' },
];
const modeChanged = computed(() => !!fs.value && !!mode.value && mode.value !== fs.value.commMode);

const plan = computed(() =>
  fs.value && draft.value
    ? planRuleChange(props.fileNo, fs.value.access, draft.value, { secureLink: fs.value.sdmEnabled, activeKey: activeKey.value, keyStates: keyStates.value })
    : null,
);
const dirty = computed(() => !!plan.value?.changes.length || modeChanged.value);
const modeLabel = (m: CommMode) => MODES.find((x) => x.id === m)?.label ?? m;
/** Who reads / writes before → after (RW counts for both), only when the rows above do not already say it. */
function effective(line: { from: string; to: string } | null, right: 'read' | 'write') {
  const before = fs.value?.access;
  const after = draft.value;
  if (!line || !before || !after) return line;
  const same = (['readWrite', right] as const).every((r) => accessLabel(before[r]) === line.from && accessLabel(after[r]) === line.to);
  return same ? null : line;
}
const effReading = computed(() => effective(plan.value?.reading ?? null, 'read'));
const effWriting = computed(() => effective(plan.value?.writing ?? null, 'write'));
const confirmOpen = ref(false);

// The rules were read again (or the tag changed): start over from them unless something was edited.
watch(
  () => fs.value?.raw ?? null,
  (now, before) => {
    if (now !== before && (!dirty.value || !draft.value)) {
      draft.value = fresh();
      mode.value = fs.value?.commMode ?? null;
    }
  },
);

// The rules are gone (tag removed or being read again): close the confirmation, so it never
// reopens by itself for whatever tag comes next.
watch(fs, (v) => {
  if (!v) confirmOpen.value = false;
});

function reset() {
  draft.value = fs.value ? { ...fs.value.access } : null;
  mode.value = fs.value?.commMode ?? null;
}

const allowed = computed(() => canDo(view.value.rights.change));
const busy = ref(false);
const error = ref<string | null>(null);

async function save(typed: string | null) {
  const s = fs.value;
  const p = plan.value;
  if (!s || !draft.value || !p || !dirty.value || !allowed.value) return;
  busy.value = true;
  error.value = null;
  try {
    const input = JSON.parse(JSON.stringify(withRules(s, draft.value)));
    if (mode.value) input.commMode = mode.value;
    await holdTag(() => call(() => api.fileChangeSettings(props.fileNo, input, p.phrase ? api.ackFor(typed) : [])));
    toast('ok', p.irreversible ? `${fileName(props.fileNo)} locked forever` : `${fileName(props.fileNo)}: access rights saved`);
    confirmOpen.value = false;
    emit('done');
  } catch (e) {
    error.value = plainError(e);
    confirmOpen.value = false;
  } finally {
    busy.value = false;
  }
}

function pill(c: AccessCond) {
  return { '--pc': accessColor(c), color: accessInk(c) };
}
const confirmLabel = computed(() => {
  if (plan.value?.irreversible) return 'Lock forever';
  if (plan.value?.phrase) return 'Allow anyone';
  return 'Save';
});
</script>

<template>
  <div class="editor">
    <div class="flex items-center gap-2">
      <Settings2 :size="14" class="text-muted" />
      <p class="flex-1 text-[12.5px] font-semibold">{{ preset === 'lock-forever' ? 'Lock forever' : 'Access rights' }}</p>
      <button type="button" class="btn btn-ghost btn-sm" :disabled="!dirty || busy" title="Back to the tag's values" @click="reset"><RotateCcw :size="13" /> Reset</button>
      <button type="button" class="btn btn-ghost btn-sm btn-icon" aria-label="Close editor" @click="emit('cancel')"><X :size="14" /></button>
    </div>

    <p v-if="!fs || !draft" class="mt-3 text-[12.5px] text-muted">Reading…</p>
    <template v-else>
      <div class="mt-3 space-y-2.5">
        <div v-for="r in RIGHTS" :key="r" class="row" :class="{ changed: draft[r] !== fs.access[r] }">
          <label :for="`re-${fileNo}-${r}`" class="lbl" :title="RIGHT_NAME[r]">{{ RIGHT_SHORT[r] }}</label>
          <div class="min-w-0 flex-1">
            <AccessPicker :id="`re-${fileNo}-${r}`" v-model="draft[r]" :disabled="busy" />
          </div>
        </div>
        <div class="row" :class="{ changed: modeChanged }">
          <span class="lbl" title="Communication mode">Comm</span>
          <div class="seg min-w-0 flex-1" role="group" aria-label="Communication mode">
            <button v-for="m in MODES" :key="m.id" type="button" class="flex-1" :aria-pressed="mode === m.id" :disabled="busy" @click="mode = m.id">{{ m.label }}</button>
          </div>
        </div>
      </div>

      <!-- Before / after -->
      <div class="preview">
        <p v-if="modeChanged && fs && mode" class="mb-1.5 text-[12px]"><span class="text-muted">Comm</span> {{ modeLabel(fs.commMode) }} → <b>{{ modeLabel(mode) }}</b></p>
        <p v-if="!dirty" class="text-[12px] text-subtle">No changes</p>
        <template v-else-if="plan && plan.changes.length">
          <ul class="space-y-1.5">
            <li v-for="c in plan.changes" :key="c.right" class="flex flex-wrap items-center gap-1.5 text-[12px]">
              <span class="w-[28px] shrink-0 text-muted">{{ RIGHT_SHORT[c.right] }}</span>
              <span class="pill old" :style="pill(c.from)">{{ accessLabel(c.from) }}</span>
              <ArrowRight :size="12" class="text-subtle" />
              <span class="pill" :style="pill(c.to)">{{ accessLabel(c.to) }}</span>
            </li>
          </ul>
          <p v-if="effReading || effWriting" class="mt-2.5 text-[12px] leading-relaxed">
            <template v-if="effReading">Read: <b>{{ effReading.from }}</b> → <b>{{ effReading.to }}</b>. </template>
            <template v-if="effWriting">Write: <b>{{ effWriting.from }}</b> → <b>{{ effWriting.to }}</b>.</template>
          </p>
          <ul v-if="plan.notes.length" class="mt-2.5 space-y-1.5">
            <li v-for="n in plan.notes" :key="n.text" class="note" :class="n.tone">
              <TriangleAlert v-if="n.tone !== 'info'" :size="14" class="mt-0.5 shrink-0" />
              <Info v-else :size="14" class="mt-0.5 shrink-0" />
              <span>{{ n.text }}</span>
            </li>
          </ul>
        </template>
      </div>

      <p v-if="error" class="mt-2 text-[12px] text-danger" role="status">{{ error }}</p>

      <div class="mt-3 flex items-center justify-end gap-2">
        <button type="button" class="btn btn-sm" @click="emit('cancel')">Cancel</button>
        <button
          type="button"
          class="btn btn-sm"
          :class="plan?.phrase ? 'btn-danger' : 'btn-primary'"
          :disabled="!dirty || !allowed || busy"
          @click="confirmOpen = true"
        >
          <LoaderCircle v-if="busy" :size="13" class="spin" /> {{ plan?.irreversible ? 'Lock forever…' : 'Save…' }}
        </button>
      </div>
    </template>

    <ConfirmDialog
      v-if="plan"
      :open="confirmOpen"
      :title="plan.irreversible ? `Lock ${fileName(fileNo)} forever` : `${fileName(fileNo)}: access rights`"
      :confirm-label="confirmLabel"
      :phrase="plan.phrase"
      :irreversible="plan.irreversible"
      :busy="busy"
      @close="confirmOpen = false"
      @confirm="save"
    >
      <ul class="mb-3 space-y-1">
        <li v-for="c in plan.changes" :key="c.right" class="text-[13px]">• {{ changeLine(c) }}</li>
        <li v-if="modeChanged && fs" class="text-[13px]">• Comm: {{ modeLabel(fs.commMode) }} → {{ mode && modeLabel(mode) }}</li>
      </ul>
      <ul v-if="plan.notes.length" class="space-y-1">
        <li v-for="n in plan.notes" :key="n.text" class="text-[12.5px]" :class="n.tone === 'danger' ? 'font-medium text-danger' : n.tone === 'warn' ? 'text-warn' : 'text-muted'">{{ n.text }}</li>
      </ul>
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.editor {
  animation: open 0.2s ease-out;
}
.row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}
.lbl {
  width: 38px;
  flex-shrink: 0;
  padding-top: 7px;
  font-size: 12px;
  font-weight: 650;
  color: var(--c-muted);
}
.row.changed .lbl {
  color: var(--c-fg);
}
.preview {
  margin-top: 12px;
}
.pill {
  display: inline-flex;
  align-items: center;
  padding: 1px 8px;
  border-radius: 99px;
  font-size: 11.5px;
  font-weight: 700;
  background: color-mix(in srgb, var(--pc) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--pc) 45%, transparent);
}
.pill.old {
  opacity: 0.6;
  text-decoration: line-through;
  text-decoration-color: color-mix(in srgb, currentColor 60%, transparent);
}
.note {
  display: flex;
  gap: 7px;
  font-size: 12px;
  line-height: 1.45;
}
.note.danger {
  color: var(--c-danger);
  font-weight: 550;
}
.note.warn {
  color: var(--c-warn);
}
.note.info {
  color: var(--c-muted);
}
@keyframes open {
  from {
    opacity: 0;
    transform: translateY(-4px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .editor {
    animation: none;
  }
}
</style>
