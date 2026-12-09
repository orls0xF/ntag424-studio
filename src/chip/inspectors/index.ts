// Inspector registry: which component shows each kind of chip part in the
// inspector panel (src/chip/Inspector.vue), its props, and the panel's title.
// Inspector.vue draws the header (title, optional tag, close); the
// component draws the body as two zones (../panel/PanelZones.vue): INFO (plain
// labels, values, badges) above and ACTIONS (real controls) below. Replace a
// component here (one file each) to change what the inspector shows; keep the props:
//
//   kind        component            props
//   'file'      FileInspector        { fileNo: 1 | 2 | 3 }
//   'key'       KeyInspector         { keyNo: 0..4 }
//   'identity'  IdentityInspector    –
//   'counter'   CounterInspector     –
//   'settings'  SettingsInspector    –
//   'tamper'    TamperInspector      –   (NTAG 424 DNA TagTamper only)
// With nothing selected the panel shows ChipGuide.

import type { Component } from 'vue';
import { partFile, partKey, partKind, type ChipPart, type PartKind } from '../chipState';
import { keyShort } from '../keys';
import { fileName } from '../panel/names';
import FileInspector from './FileInspector.vue';
import KeyInspector from './KeyInspector.vue';
import IdentityInspector from './IdentityInspector.vue';
import CounterInspector from './CounterInspector.vue';
import SettingsInspector from './SettingsInspector.vue';
import TamperInspector from './TamperInspector.vue';

/** How one kind of part is shown in the inspector. */
export interface InspectorDef {
  component: Component;
  props: (part: ChipPart) => Record<string, unknown>;
  title: (part: ChipPart) => string;
  /** A small tag after the title ('master' for Key 0), or null. */
  tag: (part: ChipPart) => string | null;
}

export const INSPECTORS: Record<PartKind, InspectorDef> = {
  file: {
    component: FileInspector,
    props: (p) => ({ fileNo: partFile(p) }),
    title: (p) => fileName(partFile(p) ?? 1),
    tag: () => null,
  },
  key: {
    component: KeyInspector,
    props: (p) => ({ keyNo: partKey(p) }),
    title: (p) => keyShort(partKey(p) ?? 0),
    tag: (p) => ((partKey(p) ?? 0) === 0 ? 'master' : null),
  },
  identity: {
    component: IdentityInspector,
    props: () => ({}),
    title: () => 'Identity',
    tag: () => null,
  },
  counter: {
    component: CounterInspector,
    props: () => ({}),
    title: () => 'SDM read counter',
    tag: () => null,
  },
  settings: {
    component: SettingsInspector,
    props: () => ({}),
    title: () => 'Configuration',
    tag: () => null,
  },
  tamper: {
    component: TamperInspector,
    props: () => ({}),
    title: () => 'Tamper loop',
    tag: () => null,
  },
};

/** The inspector entry of a part. */
export function inspectorFor(part: ChipPart): InspectorDef {
  return INSPECTORS[partKind(part)];
}
