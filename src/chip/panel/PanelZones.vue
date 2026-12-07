<script setup lang="ts">
// The two zones of a panel (inspector, and the same rule in drawers):
//   info      plain labels, values and badges (no borders, boxes or hover)
//   actions   the real controls only, in a footer that stays in view
// The info zone scrolls; the actions zone keeps to the bottom and scrolls on its
// own when an editor opened in it is taller than its room.
//
// Slots
//   info      the INFO zone
//   actions   the ACTIONS zone (omitted: no footer)
</script>

<template>
  <div class="zones">
    <div class="zone-info" data-zone="info">
      <slot name="info" />
    </div>
    <div v-if="$slots.actions" class="zone-actions" data-zone="actions">
      <slot name="actions" />
    </div>
  </div>
</template>
