<script setup lang="ts" generic="T extends string">
// One option of a plain-language choice, drawn as a selectable card with a
// title and one line of explanation. Group several with the same v-model; the
// default slot shows extra fields under the selected option.
//
// Props
//   value:        T        the value this option stands for
//   title:        string
//   description?: string
//   disabled?:    boolean
//   name:         string   radio group name (same for every option of the group)
// Model: the selected value.

const props = defineProps<{ value: T; title: string; description?: string; disabled?: boolean; name: string }>();
const model = defineModel<T>({ required: true });
</script>

<template>
  <div
    class="rounded-xl border transition-colors"
    :class="[
      model === props.value ? 'border-accent bg-accent-soft/40' : 'border-line bg-surface',
      disabled ? 'opacity-60' : 'hover:border-accent/60',
    ]"
  >
    <label class="flex items-start gap-3 px-4 py-3" :class="disabled ? 'cursor-not-allowed' : 'cursor-pointer'">
      <input v-model="model" type="radio" class="mt-0.5 size-4 shrink-0 accent-(--c-accent)" :name="name" :value="value" :disabled="disabled" />
      <span class="min-w-0">
        <span class="block font-semibold">{{ title }}</span>
        <span v-if="description" class="mt-0.5 block text-muted">{{ description }}</span>
      </span>
    </label>
    <div v-if="model === props.value && $slots.default" class="px-4 pb-4 pl-11">
      <slot />
    </div>
  </div>
</template>
