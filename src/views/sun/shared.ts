// State shared between the SUN template builder and the verifier.
import { ref } from 'vue';
import type { SunTemplate } from '../../lib/types';

/** Last template produced by the builder (used as an SDM source by the verifier). */
export const lastTemplate = ref<SunTemplate | null>(null);

/** Active tab of the SUN / SDM view. */
export const sunTab = ref<'builder' | 'verifier'>('builder');
