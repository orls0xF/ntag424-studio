<script setup lang="ts">
// Confirmation dialog. For irreversible operations it states that the change
// cannot be undone and requires typing the exact phrase from CONFIRM (api.ts);
// the typed phrase is emitted so the caller passes it to the backend as `confirm`.
import { computed, ref, watch } from 'vue';
import { LoaderCircle, TriangleAlert } from '@lucide/vue';
import Modal from './Modal.vue';

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    confirmLabel?: string;
    /** Exact phrase the user must type; `null` for a plain confirmation. */
    phrase?: string | null;
    /** Shows the "cannot be undone" banner and the danger styling. */
    irreversible?: boolean;
    busy?: boolean;
    size?: 'sm' | 'md' | 'lg' | 'xl';
  }>(),
  { confirmLabel: 'Confirm', phrase: null, irreversible: false, busy: false, size: 'md' },
);
const emit = defineEmits<{ confirm: [phrase: string | null]; close: [] }>();

const typed = ref('');
watch(
  () => props.open,
  (o) => {
    if (o) typed.value = '';
  },
);
const ok = computed(() => !props.phrase || typed.value === props.phrase);
const danger = computed(() => props.irreversible || !!props.phrase);

function submit() {
  if (!ok.value || props.busy) return;
  emit('confirm', props.phrase ? typed.value : null);
}
</script>

<template>
  <Modal :open="open" :title="title" :tone="danger ? 'danger' : 'default'" :size="size" :persistent="busy" @close="emit('close')">
    <form class="space-y-4" @submit.prevent="submit">
      <div v-if="irreversible" class="banner banner-danger">
        <TriangleAlert :size="18" class="mt-0.5 shrink-0 text-danger" />
        <div>
          <p class="font-semibold text-danger">This cannot be undone.</p>
          <p class="mt-0.5 text-muted">The tag will keep this change for the rest of its life. There is no reset, no factory restore and no workaround.</p>
        </div>
      </div>
      <div class="text-[13px] text-fg">
        <slot />
      </div>
      <div v-if="phrase">
        <label class="label" for="confirm-phrase">
          Type <span class="mono rounded bg-danger-soft px-1.5 py-0.5 font-semibold text-danger select-all">{{ phrase }}</span> to confirm
        </label>
        <input
          id="confirm-phrase"
          v-model="typed"
          class="input mono"
          :class="{ invalid: typed.length > 0 && !ok }"
          autocomplete="off"
          spellcheck="false"
          autofocus
          :placeholder="phrase"
        />
      </div>
      <button type="submit" class="hidden" aria-hidden="true" tabindex="-1" />
    </form>
    <template #footer>
      <button class="btn" :disabled="busy" @click="emit('close')">Cancel</button>
      <button class="btn" :class="danger ? 'btn-danger' : 'btn-primary'" :disabled="!ok || busy" @click="submit">
        <LoaderCircle v-if="busy" :size="14" class="spin" />
        {{ confirmLabel }}
      </button>
    </template>
  </Modal>
</template>
