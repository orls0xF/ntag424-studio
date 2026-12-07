<script setup lang="ts">
// Explain: a small "?" button that opens a popover with a one-sentence, plain
// explanation of a term. Use it next to any word a non-expert may not know.
//
// Props
//   term?:  GlossaryTerm   key of GLOSSARY in src/lib/glossary.ts ('master key', 'keys', 'factory keys',
//                          'secure link', 'tap counter', 'lock forever', 'vault', 'UID', 'random UID',
//                          'genuine NXP chip', 'session', 'wrong try')
//   title?: string         popover title; defaults to the glossary title (or nothing)
//   text?:  string         explanation; overrides the glossary text (use it for one-off terms)
// Slot
//   default (optional)     the word itself, rendered before the "?" (e.g. <Explain term="UID">serial number</Explain>)
//
// The popover opens on click, closes on a second click, Escape, a click outside, scroll or resize.
import { computed, nextTick, onBeforeUnmount, ref, useId } from 'vue';
import { GLOSSARY, type GlossaryTerm } from '../lib/glossary';

const props = defineProps<{ term?: GlossaryTerm; title?: string; text?: string }>();

const entry = computed(() => (props.term ? GLOSSARY[props.term] : null));
const heading = computed(() => props.title ?? entry.value?.title ?? '');
const body = computed(() => props.text ?? entry.value?.text ?? '');

const open = ref(false);
const btn = ref<HTMLButtonElement | null>(null);
const pop = ref<HTMLElement | null>(null);
const pos = ref({ top: 0, left: 0 });
const popId = `explain-${useId()}`;

const WIDTH = 280;

function place() {
  const r = btn.value?.getBoundingClientRect();
  if (!r) return;
  const left = Math.min(Math.max(8, r.left + r.width / 2 - WIDTH / 2), window.innerWidth - WIDTH - 8);
  const below = r.bottom + 6;
  const h = pop.value?.offsetHeight ?? 80;
  const top = below + h > window.innerHeight - 8 ? Math.max(8, r.top - h - 6) : below;
  pos.value = { top, left };
}

function onDoc(e: MouseEvent) {
  const t = e.target as Node;
  if (btn.value?.contains(t) || pop.value?.contains(t)) return;
  close();
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopPropagation();
    close();
    btn.value?.focus();
  }
}

async function show() {
  open.value = true;
  place();
  document.addEventListener('mousedown', onDoc, true);
  document.addEventListener('keydown', onKey, true);
  window.addEventListener('scroll', close, true);
  window.addEventListener('resize', close);
  await nextTick();
  place();
}
function close() {
  if (!open.value) return;
  open.value = false;
  document.removeEventListener('mousedown', onDoc, true);
  document.removeEventListener('keydown', onKey, true);
  window.removeEventListener('scroll', close, true);
  window.removeEventListener('resize', close);
}
function toggle() {
  if (open.value) close();
  else void show();
}

onBeforeUnmount(close);
</script>

<template>
  <span class="inline-flex items-center gap-1 align-baseline">
    <slot />
    <button
      ref="btn"
      type="button"
      class="inline-flex size-4 shrink-0 cursor-pointer items-center justify-center self-center rounded-full border text-[10px] leading-none font-semibold transition-colors"
      :class="open ? 'border-accent bg-accent text-accent-fg' : 'border-line-strong text-muted hover:border-accent hover:text-accent'"
      :aria-label="heading ? `What is “${heading}”?` : 'Explain'"
      :aria-expanded="open"
      :aria-controls="open ? popId : undefined"
      @click.stop="toggle"
    >?</button>
    <Teleport to="body">
      <div
        v-if="open"
        :id="popId"
        ref="pop"
        role="note"
        class="fixed z-[60] rounded-lg border border-line bg-surface p-3 text-left text-[13px] leading-5 font-normal whitespace-normal text-fg shadow-pop"
        :style="{ top: pos.top + 'px', left: pos.left + 'px', width: WIDTH + 'px' }"
      >
        <p v-if="heading" class="mb-0.5 font-semibold">{{ heading }}</p>
        <p class="text-muted">{{ body }}</p>
      </div>
    </Teleport>
  </span>
</template>
