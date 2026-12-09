# Visual language

One meaning, one look. Before drawing something new, use a mark from this
table. If none fits, add a row here first, then build it.

## Marks

| Meaning | Look | Component |
|---|---|---|
| **Key N**: an action uses or needs it, it is unlocked, content was read with it | The key drawing from the KEYS panel, small and lying, in the key's colour and current state | `KeyMark.vue` (draws `KeyGlyph.vue`) |
| **Key state** | Solid = your own key, dashed outline = factory key, grey with "?" = not checked | `KeyGlyph.vue` states |
| **Who has a right**: Key N, Anyone, Never | The name as a label in the access colour. On the chip it is a contact pad with the right's short name (R, W, RW, C, PICC, MAC); in an inspector it is a badge. Never adds the red seal. | `PermissionBadge.vue`, `.vbadge` |
| **The unlocked key grants this right** | The same label with a stronger fill and an outline in the key's colour. No icon. | `.perm.granted`, `.vbadge.granted` |
| **Locked content**: cannot be read without a key | A padlock in the colour of the key that opens it, next to that key's label | `FileDrawer.vue`, `FileContentView.vue`, `CounterRegion.vue` |
| **Never** | Red seal | `SealIcon.vue` |
| **Result or health status** (signature valid, key in use, unlocked) | Green badge = OK, amber badge = needs attention. Never used for access rights. | `.vbadge-ok`, `.vbadge-warn` |
| **Reader or tag status** | A small green (ok) or grey (absent) dot, in the top bar only | `TopBar.vue` |
| **Warning** | Amber triangle. Irreversible actions are red. | `TriangleAlert`, `.danger` |
| **Editable value** | Input look: recessed fill, thin border, pencil at the right | `ActionButton` with `edit` |
| **Tamper loop** (TagTamper only): its state | A copper wire loop from two gold pads: whole = closed, a gap with amber ends = open, dashed = detection off or not read | `TamperRegion.vue` |
| **Your keys** (the encrypted vault, not a tag key) | Padlock closed or open, for the vault's own state | `TopBar.vue`, `VaultView.vue` |

There is no other picture of a key: no generic key icon and no coloured dot for
a key. A colour alone never stands for a key; the key's name or drawing is
always there.

## Action buttons

- Left: the action's icon. Right: the key it uses (`KeyMark`), faded while the
  button is disabled. Why it is disabled is in the tooltip.
- One icon per action, the same everywhere:

| Action | Icon |
|---|---|
| Write URI | `Link` |
| Set up SDM | `ShieldCheck` |
| Replace Key N, Replace all keys | `RefreshCcw` |
| Lock forever | red seal |
| Expert | `Wrench` |
| Read key version | `RotateCw` |
| Reveal / Hide | `Eye` / `EyeOff` |
| Copy | `Copy` |

## Colours

Each key has one colour (`--key-0` … `--key-4`), used for its drawing, its
labels, its copper traces and its pads. Anyone is green, Never is red. These
colours mean nothing else.

## Brand

`docs/brand/logo.svg` is the mark: the tag from above, a three-turn copper
antenna around the chip and the five keys as contacts in their colours. App
icons are generated from `docs/brand/logo-1024.png` (`pnpm tauri icon`);
`docs/brand/banner.png` (1280×640) is the README banner and social preview.
