<script setup lang="ts">
// Select for an access condition (Key 0..4, Anyone, Never; nibble after the name), optionally restricted.
import { computed } from 'vue';
import type { AccessCond } from '../lib/types';
import { ACCESS_CHOICES, accessLabel, accessNibble } from '../lib/fileSettings';

const props = withDefaults(defineProps<{ id?: string; options?: AccessCond[]; disabled?: boolean }>(), {
  id: undefined,
  options: () => ACCESS_CHOICES,
  disabled: false,
});
const model = defineModel<AccessCond>({ required: true });
const opts = computed(() => props.options);
</script>

<template>
  <select :id="id" v-model.number="model" class="select" :disabled="disabled">
    <option v-for="o in opts" :key="o" :value="o">{{ accessLabel(o) }} · {{ accessNibble(o) }}</option>
  </select>
</template>
