// Inspector registry: which component shows each kind of chip part in the
// inspector panel (src/chip/Inspector.vue), its props, and the panel's title.
// Inspector.vue draws the header (icon, title, subtitle, close); the component
// draws the body. Replace a component here (one file each) to change what the
// inspector shows; keep the props:
//
//   kind        component            props
//   'file'      FileInspector        { fileNo: 1 | 2 | 3 }
//   'key'       KeyInspector         { keyNo: 0..4 }
//   'identity'  IdentityInspector    –
//   'counter'   CounterInspector     –
//   'settings'  SettingsInspector    –
// With nothing selected the panel shows ChipGuide.

import type { Component } from 'vue';
import { CircleGauge, Cpu, FileText, Fingerprint, KeyRound } from '@lucide/vue';
import { FILE_META, partFile, partKey, partKind, type ChipPart, type PartKind } from '../chipState';
import { keyLabel } from '../keys';
import FileInspector from './FileInspector.vue';
import KeyInspector from './KeyInspector.vue';
import IdentityInspector from './IdentityInspector.vue';
import CounterInspector from './CounterInspector.vue';
import SettingsInspector from './SettingsInspector.vue';

/** How one kind of part is shown in the inspector. */
export interface InspectorDef {
  component: Component;
  props: (part: ChipPart) => Record<string, unknown>;
  title: (part: ChipPart) => string;
  subtitle: (part: ChipPart) => string;
  icon: Component;
}

export const INSPECTORS: Record<PartKind, InspectorDef> = {
  file: {
    component: FileInspector,
    props: (p) => ({ fileNo: partFile(p) }),
    title: (p) => FILE_META[partFile(p) ?? 1].title,
    subtitle: (p) => FILE_META[partFile(p) ?? 1].purpose,
    icon: FileText,
  },
  key: {
    component: KeyInspector,
    props: (p) => ({ keyNo: partKey(p) }),
    title: (p) => {
      const k = partKey(p) ?? 0;
      return k === 0 ? 'Master key (key 0)' : keyLabel(k);
    },
    subtitle: (p) => ((partKey(p) ?? 0) === 0 ? 'Changes keys and settings' : 'AES-128'),
    icon: KeyRound,
  },
  identity: {
    component: IdentityInspector,
    props: () => ({}),
    title: () => 'Identity',
    subtitle: () => 'UID, version, originality',
    icon: Fingerprint,
  },
  counter: {
    component: CounterInspector,
    props: () => ({}),
    title: () => 'Tap counter',
    subtitle: () => 'SDM read counter',
    icon: CircleGauge,
  },
  settings: {
    component: SettingsInspector,
    props: () => ({}),
    title: () => 'Chip settings',
    subtitle: () => 'Random ID, LRP, failed tries',
    icon: Cpu,
  },
};

/** The inspector entry of a part. */
export function inspectorFor(part: ChipPart): InspectorDef {
  return INSPECTORS[partKind(part)];
}
