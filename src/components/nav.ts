// Sidebar navigation entries, in order (also used for Ctrl/Cmd+1..7 shortcuts).
import type { Component } from 'vue';
import { FileText, KeyRound, LayoutDashboard, Link, Settings2, SquareTerminal, Vault } from '@lucide/vue';
import type { ViewId } from '../state/app';

/** One sidebar entry. */
export interface NavItem {
  id: ViewId;
  label: string;
  icon: Component;
}

/** All views, in sidebar order. */
export const NAV: NavItem[] = [
  { id: 'overview', label: 'Overview', icon: LayoutDashboard },
  { id: 'files', label: 'Files', icon: FileText },
  { id: 'sun', label: 'SUN / SDM', icon: Link },
  { id: 'keys', label: 'Keys', icon: KeyRound },
  { id: 'config', label: 'Configuration', icon: Settings2 },
  { id: 'vault', label: 'Vault', icon: Vault },
  { id: 'console', label: 'APDU Console', icon: SquareTerminal },
];
