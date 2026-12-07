// Tells a component that it is shown inside a dialog over the chip (ModalHost)
// or inside a side drawer (DrawerHost), so page-style pieces (PageHeader,
// TaskPage) adapt: no page title of their own, a Close control instead of
// "Back". ModalHost also lets the content report that it is busy talking to the
// tag, so the dialog cannot be closed in the middle.

import { inject, type InjectionKey } from 'vue';

/** What a dialog or drawer offers to the component inside it. */
export interface EmbedContext {
  kind: 'modal' | 'drawer';
  /** Marks the dialog busy (cannot be closed) or not. No-op in a drawer. */
  setBusy(busy: boolean): void;
  /** Closes the dialog or drawer. A dialog re-reads the tag (see goHome). */
  close(): void;
}

export const EMBED: InjectionKey<EmbedContext> = Symbol('embed');

/** The surrounding dialog or drawer, or null on a plain page. */
export function useEmbed(): EmbedContext | null {
  return inject(EMBED, null);
}
