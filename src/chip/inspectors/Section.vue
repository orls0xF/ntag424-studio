<script setup lang="ts">
// A titled block of the inspector body.
defineProps<{ title: string }>();
</script>

<template>
  <section class="border-t border-line px-5 py-4 first:border-t-0">
    <h3 class="section-label mb-2.5">{{ title }}</h3>
    <slot />
  </section>
</template>
