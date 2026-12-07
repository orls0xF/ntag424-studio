// Sidebar navigation entries, in order. The visible entries, in order, are also
// the targets of the Ctrl/Cmd+1..9 shortcuts.
import type { Component } from 'vue';
import { FileText, House, KeyRound, LayoutDashboard, Link, LockKeyhole, Settings2, SquareTerminal } from '@lucide/vue';
import type { AdvancedViewId, ViewId } from '../state/app';

/** One sidebar entry. */
export interface NavItem<Id extends ViewId = ViewId> {
  id: Id;
  label: string;
  icon: Component;
}

/** Always visible: Home and the vault. */
export const MAIN_NAV: NavItem[] = [
  { id: 'home', label: 'Home', icon: House },
  { id: 'vault', label: 'Your keys', icon: LockKeyhole },
];

/** Expert views, inside the collapsible "Advanced" group. */
export const ADVANCED_NAV: NavItem<AdvancedViewId>[] = [
  { id: 'overview', label: 'Tag details', icon: LayoutDashboard },
  { id: 'files', label: 'Files', icon: FileText },
  { id: 'sun', label: 'Secure link builder', icon: Link },
  { id: 'keys', label: 'Keys', icon: KeyRound },
  { id: 'config', label: 'Configuration', icon: Settings2 },
  { id: 'console', label: 'Command console', icon: SquareTerminal },
];

/** True for a view that belongs to the Advanced group. */
export function isAdvancedView(id: ViewId): id is AdvancedViewId {
  return ADVANCED_NAV.some((n) => n.id === id);
}

/** Entries currently visible in the sidebar, in order. */
export function visibleNav(advancedOpen: boolean): NavItem[] {
  return advancedOpen ? [...MAIN_NAV, ...ADVANCED_NAV] : MAIN_NAV;
}
