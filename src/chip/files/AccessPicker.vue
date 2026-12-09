<script setup lang="ts">
// A select for one rule of a file: Anyone, Key 0..4 or Never. It wears the
// colour of the chosen value (key colour, green Anyone, red Never) and its icon.
//
// Props
//   id?:        string     id of the <select> (for a <label for>)
//   disabled?:  boolean
//   choices?:   AccessCond[]   the values offered (default: Anyone, Key 0..4, Never)
// Model
//   v-model:    AccessCond
import { Globe, ChevronDown } from '@lucide/vue';
import KeyMark from '../KeyMark.vue';
import type { AccessCond } from '../../lib/types';
import { FREE, NEVER } from '../../lib/fileSettings';
import { accessColor, accessInk } from '../keys';
import SealIcon from '../SealIcon.vue';
import { RULE_CHOICES, choiceLabel } from './rules';

withDefaults(defineProps<{ id?: string; disabled?: boolean; choices?: readonly AccessCond[] }>(), { id: undefined, disabled: false, choices: () => RULE_CHOICES });
const model = defineModel<AccessCond>({ required: true });
</script>

<template>
  <div class="picker" :class="{ disabled }" :style="{ '--pc': accessColor(model), '--pi': accessInk(model) }">
    <span class="sw" aria-hidden="true">
      <SealIcon v-if="model === NEVER" :size="12" />
      <Globe v-else-if="model === FREE" :size="12" :stroke-width="2.4" />
      <KeyMark v-else :key-no="model" :length="24" />
    </span>
    <select :id="id" v-model.number="model" class="sel" :disabled="disabled">
      <option v-for="c in choices" :key="c" :value="c">{{ choiceLabel(c) }}</option>
    </select>
    <ChevronDown :size="13" class="chev" aria-hidden="true" />
  </div>
</template>

<style scoped>
.picker {
  position: relative;
  display: flex;
  align-items: center;
  height: 32px;
  border-radius: 9px;
  border: 1px solid color-mix(in srgb, var(--pc) 50%, transparent);
  background: color-mix(in srgb, var(--pc) 11%, var(--c-surface));
  transition: border-color 0.15s, background 0.15s;
}
.picker:hover:not(.disabled) {
  border-color: var(--pc);
}
.picker:focus-within {
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--pc) 45%, transparent);
}
.picker.disabled {
  opacity: 0.55;
}
.sw {
  position: absolute;
  left: 9px;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 18px;
  border-radius: 6px;
  color: var(--pi);
  background: color-mix(in srgb, var(--pc) 20%, transparent);
  pointer-events: none;
}
.sel {
  appearance: none;
  -webkit-appearance: none;
  width: 100%;
  height: 100%;
  padding: 0 28px 0 34px;
  border: 0;
  outline: none;
  background: transparent;
  font-size: 12.5px;
  font-weight: 650;
  color: var(--pi);
  cursor: pointer;
}
.sel:disabled {
  cursor: not-allowed;
}
.sel option {
  color: var(--c-fg);
  background: var(--c-surface);
  font-weight: 500;
}
.chev {
  position: absolute;
  right: 9px;
  color: var(--pi);
  pointer-events: none;
}
</style>
