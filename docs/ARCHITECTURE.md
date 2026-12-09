# NTAG 424 Studio — architecture and contract

Desktop developer tool (Tauri 2 + Vue 3 + TypeScript) to inspect and manipulate
NXP **NTAG 424 DNA** tags through a PC/SC reader (tested reader: ACS ACR1252,
PICC interface). Everything is in **English**: UI text, messages, errors, code, comments, docs.

This file is the contract between the Rust core, the Tauri command layer and the
UI. If you need to change it, change it here first and keep every side aligned.

## Hard rules

1. **Never talk to a real reader or tag during development or tests.** Protocol
   code is tested only through `MockTransport` with scripted APDUs. Only the
   human runs the app against hardware.
2. **Key material never goes to logs**, panic messages or error strings. Keys
   reach the UI only through explicit calls (`vault_reveal_key`, results of
   `key_generate`) that the user triggers.
3. **Irreversible operations need an explicit permission**: the command fails
   with `AppError::ConfirmationRequired`, before any APDU, unless its `allow`
   list carries the matching `Ack`. So no call path does them by default. How a
   person confirms is the UI's job: it asks for the phrase below (Key 1–4
   without a backup need no phrase) and then sends the `Ack`.

   | Operation | `Ack` · UI phrase |
   |---|---|
   | `file_change_settings` that sets any access condition to `F` on Change, or that disables SDM on a file whose Change will be `F` | `lock_forever` · `LOCK FOREVER` |
   | `file_change_settings` that sets Change to `E` (anyone could then change or lock the settings without a key) | `free_change` · `FREE CHANGE` |
   | `config_failed_ctr` that enables the counter with a limit below 10 or a decrement of 0 (key 0 can be blocked for good) | `key_lockout` · `KEY LOCKOUT RISK` |
   | `config_set_random_id` | `random_id` · `RANDOM UID FOREVER` |
   | `config_enable_lrp` | `lrp` · `LRP FOREVER` |
   | `key_change` when the new key cannot be saved to an unlocked vault (a random key is then returned once in `newKeyHex`) | `no_backup` · `NO BACKUP` (Key 0 only) |
   | `apdu_raw` with native command `C4`, `5F` or `5C` (wrapped `90 xx`); `native_in_session` with those codes | `raw_risk` · `RAW RISK` |
   | `config_set` option `04` with bit 2 (chained WriteData in MAC/Full off, permanent) | `chained_write_off` · `NO CHAINED WRITE` |
   | `config_tag_tamper` with `enable`, or `config_set` option `07` with bit 0 (Tag Tamper on, permanent) | `tag_tamper` · `TAMPER FOREVER` |
| `config_set`: option `00` UseRID / `05` LRP bit / risky `0A` values; `file_change_settings_raw`: Change `F` / `E` in the bytes | same Acks as the specific commands |

4. **Key change is save-first when Your keys is unlocked**: before sending
   `ChangeKey`, the new key is written to the vault with status `pending`; after the tag accepts it, the app
   proves it by authenticating with the new key, then marks it `active` and the
   old one `retired` (kept in history). On any failure the pending entry stays,
   so the key is never lost: every record (active, pending, retired) has an
   `id` and can be revealed, used (`KeyRef` with `id`) and promoted
   (`vault_set_key_status`).
5. Any raw APDU (except reader pseudo-APDUs, CLA `FF`) or any error inside
   secure messaging **invalidates the current session** (counters would be out of sync).

## Rust layout (`src-tauri/src`)

| File | Owner | Content |
|---|---|---|
| `error.rs` | done | `AppError` (serialises to `{code,message,sw}`), `AppResult` |
| `ntag/crypto.rs` | done, tested | AES block/CBC/CMAC, `mac_truncate` (odd bytes), `pad_m2`, `crc32_nk`, `rotl1`, `xor16` |
| `ntag/lrp.rs` | done, tested | LRP (AN12304): secret plaintexts, updated keys, eval, LRICB, CMAC-LRP; `LrpKey` (zeroized, no `Debug`) |
| `ntag/apdu.rs` | done | `Transport` trait, `Response`, `wrap_native`, `MockTransport` (tests) |
| `ntag/session.rs` | core-protocol | `Session` (mode AES or LRP), EV2/LRP First/NonFirst auth, secure messaging Plain/MAC/Full, chaining |
| `ntag/commands.rs` | core-protocol | high-level tag commands (below) |
| `ntag/model.rs` | core-model | `VersionInfo`, `FileSettings`, `AccessRights`, `SdmSettings`, `CommMode` + encode/decode |
| `ntag/ndef.rs` | core-model | NDEF URI/Text records, T4T file (NLEN) encode/decode, URI prefix table |
| `ntag/sun.rs` | core-model | SUN template builder (offsets) and offline SUN verifier |
| `ntag/originality.rs` | core-model | Read_Sig verification, NXP secp224r1 public key |
| `reader.rs` | reader | PC/SC: list/connect/disconnect, card monitor thread, `PcscTransport: Transport`, UID via `FF CA 00 00 00` |
| `vault.rs` | vault | encrypted key vault |
| `api.rs` | integrator | `#[tauri::command]`s, `AppState`, events |
| `lib.rs` | integrator | builder, plugins, command registration |

All Rust structs crossing to the UI use `#[serde(rename_all = "camelCase")]`.
Hex strings are **uppercase, no spaces**. Tauri maps camelCase invoke args to
snake_case Rust params.

### Protocol facts (NT4H2421Gx datasheet Rev 3.0, AN12196)

- Native commands are wrapped `90 CMD 00 00 Lc DATA 00`. `91AF` = more frames.
- Select NDEF app: `00 A4 04 00 07 D2760000850101 00`. Without it, auth targets
  PICC level (key 0 → `9140`, others → `919D`).
- **AuthenticateEV2First** (`71`, data `KeyNo || LenCap(00)`): part 1 returns
  `E(K, RndB)`; send `E(K, RndA || rotl(RndB))` with `AF`; response
  `E(K, TI || rotl(RndA) || PDcap2 || PCDcap2)`. IV zero, CBC.
  Session keys: `SV1 = A5 5A 00 01 00 80 || RndA[0..2] || (RndA[2..8] ⊕ RndB[0..6]) || RndB[6..16] || RndA[8..16]`,
  `SV2` same with prefix `5A A5`; `KSesAuthENC = CMAC(K, SV1)`, `KSesAuthMAC = CMAC(K, SV2)`.
  `CmdCtr = 0` after EV2First. **AuthenticateEV2NonFirst** (`77`) keeps TI and CmdCtr.
- Secure messaging: command MAC = `MACt(KSesAuthMAC, Cmd || CmdCtr(LE16) || TI || CmdHeader || [encrypted]CmdData)`.
  Command IV = `E(KSesAuthENC, A5 5A || TI || CmdCtr || 00×8)`; data padded with `pad_m2` (always).
  `CmdCtr` is incremented after the command; **response** MAC input =
  `RC(00) || CmdCtr(new) || TI || RespData` and response IV =
  `E(KSesAuthENC, 5A A5 || TI || CmdCtr(new) || 00×8)` (validated on a real tag:
  using the pre-increment counter for the response IV gives garbage).
  Always verify the response MAC; on mismatch fail and drop the session.
- Comm modes: `Plain` (`X0b`), `MAC` (`01b`), `Full` (`11b`). File 01/02 default
  Plain, file 03 Full. Free-access (`E`) commands under a session use Plain.
- **ChangeKey** (`C4`, always Full, header `KeyNo`): key 0 → data `NewKey || KeyVer`;
  keys 1–4 → `(NewKey ⊕ OldKey) || KeyVer || CRC32NK(NewKey)`. Changing key 0
  ends the session (no response MAC). Needs auth with key 0.
- **ChangeFileSettings** (`5F`, Full, header `FileNo`), **GetFileSettings** (`F5`),
  **GetCardUID** (`51`, Full), **ReadData** (`AD`), **WriteData** (`8D`),
  **GetKeyVersion** (`64`), **SetConfiguration** (`5C`, Full, option byte in header),
  **GetFileCounters** (`F6`, Full), **Read_Sig** (`3C`, data `00`, 56-byte signature;
  Full when authenticated / needs auth when Random ID is enabled), **GetVersion** (`60` + `AF`×2).
- Access condition nibbles: `0..4` key, `E` free, `F` never. AccessRights field
  (2 bytes LSB first) = `Read<<12 | Write<<8 | ReadWrite<<4 | Change`.
- SDM (FileOption bit 6), SDMOptions: bit7 UID, bit6 SDMReadCtr, bit5 ReadCtrLimit,
  bit4 SDMENCFileData, bit0 ASCII. SDMAccessRights (LSB first):
  `MetaRead<<12 | FileRead<<8 | 0xF<<4 | CtrRet`. Offsets are 3 bytes LSB first,
  present according to the datasheet table (UIDOffset/ReadCtrOffset only with
  MetaRead = E; PICCDataOffset with MetaRead 0..4; MACInputOffset, ENCOffset,
  ENCLength, MACOffset with FileRead ≠ F; ReadCtrLimit when bit5).
- SUN: `PICCData = AES-CBC-dec(MetaReadKey, IV 0, 16 bytes)` = `PICCDataTag || UID(7) || Ctr(3 LE) || random`.
  `SV2 = 3C C3 00 01 00 80 || UID || Ctr`, `SesSDMFileReadMACKey = CMAC(FileReadKey, SV2)`,
  `SDMMAC = MACt(SesKey, file[MACInputOffset..MACOffset])` (the ASCII text, may be empty).
  SV1 (`C3 3C …`) gives the ENC key for SDMENCFileData, IV `E(SesENC, Ctr || 00×13)`.
- Counter: `SDMReadCtr` resets to 0 when SDM is (re)enabled.
- **TagTamper** (NT4H2421Tx datasheet Rev 3.0, GetVersion HW subtype `08`):
  `GetTTStatus` = `90 F7 00 00 00` (§11.9.1) measures the loop and answers
  `TTPermStatus || TTCurrStatus`, ASCII `C` close / `O` open / `I` invalid (feature
  off); Plain without auth, Full with it; `919D` = TTStatusKey F, `91AE` = needs
  TTStatusKey. SetConfiguration option `07` (Table 50) = `TTConfig` (bit 0 enables,
  permanent, §10.1) `|| TTStatusKey` (0-4, E free = default, F none). SDMOptions
  bit 3 = TTStatus mirror; `TTStatusOffset` (3 bytes) sits after PICCDataOffset
  (Tables 69/73); 2 ASCII bytes, no hex encoding (§9.3.5), not overlapping
  UID/Ctr/PICCData/SDMMAC; inside SDMENCFileData only in its plaintext half
  (then encrypted). Template tokens `{TT}` (plain) and `{ENC:n:TT}` (encrypted, at
  the plaintext start); the verifier returns `ttStatus`. Not modelled: any
  read-back of TTStatusKey (the chip has none).
- **LRP** (datasheet §9.2, §9.3, AN12304, AN12321): AuthenticateLRPFirst = `71`
  with `KeyNo 06 020000000000`; part 1 answers `01 || RndB` (plain); part 2 sends
  `RndA || MACLRP(SesAuthMAC, RndA || RndB)`, answer `ELRP(SesAuthENC, TI || PDCap2 || PCDCap2) ||
  MACLRP(SesAuthMAC, RndB || RndA || enc)`. `SV = 00 01 00 80 || context || 96 69`,
  master = `MACLRP(K, SV)`, MAC/ENC = its updated keys 0/1. NonFirst (`77`) answers
  `PICCResp` only. EncCtr (32-bit, big-endian LRICB counter) starts at 1 after
  First, 0 after NonFirst, advances per block; MAC/Full otherwise as AES. An AES
  request to an LRP tag gets `919D`; an LRP request to an AES tag gets the AES
  answer. SDM: PICCData = `PICCRand(8) || LRICB(MetaRead k0, ctr PICCRand)` (48
  ASCII); `SV = 00 01 00 80 || [UID] [Ctr] [00…] || 1E E1`; SDMENCFileData counter
  `Ctr(LE) || 000000`.

## Tauri commands

Every command returns `Promise<T>`; errors reject with `{ code, message, sw }`.
For `card` errors `message` is the bare text and the status word is only in `sw`.
Types live in `src/lib/types.ts`, wrappers in `src/lib/api.ts` (both written
first, by hand; keep in sync).

Reader
- `reader_list() -> ReaderInfo[]`
- `reader_connect(name: string | null) -> ReaderStatus` (null = first reader whose name contains `PICC`, else first)
- `reader_disconnect() -> ReaderStatus`
- `reader_status() -> ReaderStatus`
- Event `reader-status` (payload `ReaderStatus`) on reader/card changes (monitor thread, ~250 ms poll via `get_status_change`).
- Event `apdu-log` (payload `ApduLogEntry`) for every exchanged APDU.

Tag
- `tag_info() -> TagInfo` (anticollision UID, ATS if available, GetVersion decoded; selects the NDEF app without a session, GetVersion in MAC mode inside one: the session is kept)
- `auth(keyNo, key: KeyRef, mode: CryptoMode | null, nonFirst?: bool, pcdCap2?: hex) -> SessionInfo` (nonFirst = AuthenticateEV2/LRPNonFirst in the session; pcdCap2 = 0..6 bytes sent instead of the default) (null = mode known for the tag, else AES with an LRP retry on `919D`; `SessionInfo.mode`, `TagInfo.cryptoMode`)
- `auth_logout() -> void`
- `session_info() -> SessionInfo | null`
- `tag_get_card_uid() -> string` (needs session)
- `originality_check() -> OriginalityResult`
- `tt_get_status() -> TtStatus` (TagTamper only; Plain, or Full in a session)

Files
- `file_get_settings(fileNo) -> FileSettings`
- `file_read(fileNo, offset, length, commMode: CommMode | null) -> FileData` (null = use file settings)
- `file_write(fileNo, offset, dataHex, commMode: CommMode | null) -> void`
- `file_change_settings(fileNo, input: FileSettingsInput, confirm: string | null) -> FileSettings`
- `file_get_counters(fileNo) -> number`
- `ndef_read(keepSession?: bool) -> NdefReadInfo` (`NdefInfo` + `sessionDropped`; keepSession reads inside the session)
- `file_change_settings_raw(fileNo, dataHex, mode: CommMode | null, allow) -> FileSettings`
- `ndef_write(records: NdefRecordInput[]) -> NdefInfo` (writes NLEN=0, body, NLEN)

Keys
- `key_get_version(keyNo) -> number`
- `key_generate() -> string` (32 hex, CSPRNG)
- `key_change(req: ChangeKeyRequest, allow, verify?: bool) -> ChangeKeyResult` (verify false: no re-authentication, session left as ChangeKey left it)

Configuration
- `config_set_random_id(confirm)`, `config_enable_lrp(confirm)`,
  `config_failed_ctr(enabled, limit, decrement, confirm: string | null)` (limit/decrement sent as given, also when disabled).
- `config_set(option, dataHex, allow)`: any SetConfiguration option (needs key 0).
- `config_tag_tamper(enable, statusKey, allow)`: option `07` (needs key 0; `enable` needs `tag_tamper`).

SUN
- `sun_build_template(input: SunTemplateInput) -> SunTemplate` (pure)
- `sun_verify(input: SunVerifyInput) -> SunVerifyResult` (pure, works offline; `input.mode` aes | lrp, also on `SunTemplateInput`; `input.fileHex` = file as read from the tag, offsets taken from it)

Console
- `apdu_raw(hex, confirm: string | null) -> RawApduResult` (CLA `FF` keeps the session)
- `native_in_session(cmd, headerHex, dataHex, mode: CommMode, allow) -> RawApduResult` (session's secure messaging, AES or LRP)

Vault
- `vault_status() -> VaultStatus`
- `vault_create(path, password) -> VaultStatus`, `vault_open(path, password) -> VaultStatus`, `vault_lock() -> VaultStatus`
- `vault_list() -> VaultEntry[]` (no key bytes)
- `vault_reveal_key(uid, keyNo, id: string | null) -> string` (null = active, else newest pending)
- `vault_set_key_status(uid, keyNo, id, status) -> VaultEntry` (`active` retires the slot's other active record)
- `vault_put_key(uid, keyNo, keyHex, version, status, note) -> VaultEntry`
- `vault_set_label(uid, label, notes) -> VaultEntry`
- `vault_change_password(oldPassword, newPassword) -> VaultStatus`
- `vault_backup(destPath) -> void` (refuses to replace an existing file that is not a vault)
- `vault_set_auto_lock(minutes) -> VaultStatus` (0 = never; default 15). Passwords: non-empty only.
- Event `vault-status` (payload `VaultStatus`) when the idle auto-lock (checked every 30 s) locks the vault.

## Command-layer behaviour (integration notes)

- All commands run on Tauri's blocking pool. Lock order is always
  `reader → session → vault`; `KeyRef`s are resolved before the reader is locked.
- `CommMode` is defined once, in `ntag/model.rs` (`session.rs` re-exports it).
- Session lifetime: dropped on any error other than `input`,
  `confirmation_required` or `vault`; on `reader_connect`/`reader_disconnect`,
  `apdu_raw` (not CLA `FF`), ChangeKey of key 0, LRP
  enable; when the reader reconnects to a tag (`card_generation` changes); and
  when the monitor sees the tag leave the field.
- Without a session, every tag command first selects the NDEF application
  (resets any authentication left on the PICC). File commands use native
  `ReadData`/`WriteData`, never ISO commands. With `commMode = null` the mode is
  derived from `GetFileSettings`: Plain without a session; under a session the
  file's mode when the session key grants access, Plain when only free (`E`)
  access does. `ChangeFileSettings` and `GetFileCounters` follow the same rule
  (Full when keyed). `length = 0` in `file_read` reads to the end of the file.
- `ndef_read` reads the whole file 02 with one `ReadData` pass from offset 0,
  like a phone: when SDM is enabled and read access is free, an open session is
  dropped and the application re-selected first, because the tag does not
  mirror inside a session (§9.3); `sessionDropped` reports it. `file_read`
  keeps the session, so inside a session it returns the static template.
- `file_change_settings`: if `ChangeFileSettings` was accepted but the
  read-back fails, the error says the new settings are active.
- `key_change`: with the vault locked it needs `NO BACKUP`; a random key is
  then returned once in `newKeyHex`. The new key is saved as
  `pending` under the real UID from `GetCardUID`, then `ChangeKey`; verification
  authenticates with the new key (EV2First). For keys 1..4 the session is then
  re-authenticated with key 0 only if `masterKey` was given; otherwise it stays
  on key N. A `KeyRef` of kind `vault` resolves to the record `id` when given,
  else to the active key, else the newest pending one. `ChangeKeyResult.pendingKeyId`
  names the new record while it is still pending.
- SetConfiguration data: Random ID = option `00`, data `02`; LRP = option `05`,
  data `00000000 02 000000 00 00`; failed-auth counter = option `0A`,
  `enabled || limit (LE16, ≥ 1) || decrement (LE16)`; when disabling, the tag
  ignores limit and decrement and the factory values 1000/10 are sent.
- SDM settings are checked against the Table 71 PARAMETER_ERROR rules before
  sending: SDMMetaRead must be `F` when neither UID nor SDMReadCtr is mirrored,
  must not be `F` with UID mirroring, and SDMCtrRet must be `F` without
  SDMReadCtr. The SUN builder forces SDMCtrRet to `F` (with a warning) when the
  template has no counter.
- SUN template `offsets[].name` is one of `URIText`, `PICCData`, `UID`,
  `SDMReadCtr`, `SDMENCFileData`, `SDMMACInput`, `SDMMAC` (`SunOffsetName`).
- The crypto mode learned per card connection (auth or LRP enable) is kept in
  `AppState` and used by the next `auth` and `tag_info`; `lib/api.ts` passes the
  last known mode to the SUN calls.
- SUN `{MACSTART}` default: the MAC input starts at the first byte of the URL
  text after the abbreviated NDEF URI prefix (e.g. after `https://www.`).
- `apdu-log` `in` entries carry the response data in `hex` and the status word
  in `sw` (as in `RawApduResult`).

## Vault file format

JSON envelope, atomic write (temp file + fsync + rename), previous version kept
as `<file>.bak`:

```json
{ "format": "ntag424-vault", "version": 1,
  "kdf": { "alg": "argon2id", "mKiB": 65536, "t": 3, "p": 1, "salt": "<hex 16>" },
  "cipher": { "alg": "aes-256-gcm", "nonce": "<hex 12>" },
  "ciphertext": "<hex>" }
```

Plaintext JSON: `{ "entries": [ { "uid", "label", "notes", "createdAt", "updatedAt",
"keys": [ { "id", "keyNo", "keyHex", "version", "status": "active|pending|retired", "createdAt", "note" } ] } ] }`.
`id` is 16 random hex characters; records written without one get `legacy-<index>`
on load (records are only ever appended).
New nonce on every save; AAD = the envelope header without ciphertext. Derived
key, Argon2 working memory and plaintext held in `Zeroizing` buffers (the
plaintext buffer is sized up front, never reallocated; `aes`, `aes-gcm` and
`argon2` use their `zeroize` features); `vault_lock` wipes them; auto-lock
after 15 minutes idle. `vault_change_password` also rewrites `<file>.bak`
under the new password. Never store the password. The last vault path (not the
password) is remembered in the app config dir as `settings.json`.

## UI (`src`)

Vue 3 `<script setup lang="ts">`, Tailwind CSS v4 (`@tailwindcss/vite`),
`@lucide/vue` icons. Modern dark-first design, light mode supported.
Every mark (keys, rights, padlocks, status dots, action icons) follows one
visual language: see [DESIGN.md](DESIGN.md).

**One screen that shows the chip** (`src/chip/`, `ChipScreen.vue`). No sidebar
and no separate pages: a slim top bar (`TopBar.vue`: reader, tag, "Unlocked
with: Key N" + Lock again, demo controls, "Your keys", command log, theme), the
chip drawing (`ChipCanvas.vue`) and an inspector panel at the right
(`Inspector.vue`). Multi-step work opens as a dialog over the chip
(`ModalHost.vue`), the vault, command log and raw console as side drawers
(`DrawerHost.vue`). Keyboard: Escape closes the drawer, else the dialog (not
while it talks to the tag), else the selection; `L` command log; `V` Your keys.

- **Drawing**: the board (plain surface), the NFC antenna (`AntennaCoil.vue`: three thin copper turns,
  brighter while a tag is present, the turns flash once on every `apdu-log`
  command, leads into the antenna pins LA / LB) and the chip with its regions:
  Identity (UID, product and production week, originality signature check
  `GenuineBadge.vue`), SDM read counter (`Odometer.vue`, its R pad = SDMCtrRet),
  Files (`FileDrawer.vue` × 3, named by their technical names "File 01 · CC",
  "File 02 · NDEF", "File 03 · Data": content text / hex, a locked plate with
  the key(s) that read it, "Locked forever", fill bar, and on the right edge a
  column of contact pads `PermissionBadge.vue`: R / W / RW / C, plus PICC / MAC
  for SDM), Keys (`KeyRing.vue`: five rows, a bar in the key colour, the key drawn lying
  down (`KeyGlyph.vue`: solid = own, dashed = factory, grey "?" = unknown),
  "Key N", factory / own / unknown; the unlocked row is tinted, its key glows
  and it says "unlocked"),
  Configuration (Random ID, LRP, failed-auth limit; its C pad = Key 0).
  Main-screen copy is names, values and badges only; a "?" (`terms.ts`, which
  maps short keys onto `lib/glossary.ts`, the one place for definitions) only on
  CC, NDEF, SDM, LRP, Random ID and the originality signature.
  No tag: greyed out with "No tag" / "No reader".
- **Design system** (`keys.ts`, `chip.css`): one colour per key, used wherever
  that key is referenced (Key 0 gold, 1 blue, 2 violet, 3 teal, 4 rose), green
  Anyone, red Never with a seal; CSS variables `--key-N` (fill) and
  `--key-N-ink` (text) for both themes. Motion respects
  `prefers-reduced-motion`.
- **Traces** (`BoardTraces.vue`): copper only where a relation is real: from a
  key row (`data-key-pad="N"`) to every pad that key grants (`data-wire="N"`).
  Each key has its own lane in the gutter between the files and the keys
  column; traces are orthogonal with 45° corners, always drawn and faint, with
  a board-coloured halo that leaves a gap where they cross another lane.
  Pointing at a key (or at a pad it grants) sets `data-tracing="N"` on the
  screen root (`TraceLayer.vue`): its traces brighten, the other traces and
  every `.cx-dimmable` without N in its `data-opens` fade (CSS only).
- **Performance** (the macOS window is WKWebView, much slower than Chrome with
  effects): no `filter`, `backdrop-filter`, `drop-shadow` or SVG filters on the
  chip screen (locked content is an opaque hatched plate `.cx-locked`, the real
  content is not rendered under it); no infinite animations except the loading
  spinner (`.spin`); hover is opacity only, switched by one `data-tracing`
  attribute on the screen root, no per-element transitions and no DOM reads;
  regions and drawers use `contain: layout paint` (`.cx-contain`); animate only
  `transform` / `opacity`. The traces are routed only when the layout changes
  (a `ResizeObserver` on the board, its regions, drawers and key rows; a new
  tag, new rules or another unlocked key), all reads in one animation frame
  before one write; the SVG sits inside the board, so scrolling needs nothing.
- **State** (`chipState.ts`) sits on `src/state/summary.ts`, which does all the
  reading: tag info, GetFileSettings of files 1–3, file 2 like a phone, files 1
  and 3 when free or opened by the unlocked key, the tap counter when it can be
  read. Never authenticates by itself. Per-key knowledge (factory / custom /
  unknown) comes from every authentication attempt (`api.onAuthOutcome`).
  After any command that may change the tag (`api.onTagChange`) the tag is read
  again as soon as nothing else talks to it (no dialog, no console, no
  `holdTag()`); re-reading keeps an unlocked key (tag info, which would end the
  session, is only read when no key is unlocked). Unlocking or locking a key
  re-reads only what depends on it.
- **Inspector** (`inspectors/index.ts` registry): FileInspector, KeyInspector,
  IdentityInspector, CounterInspector, SettingsInspector; nothing selected shows
  `ChipGuide.vue` (INFO: the issues, one plain line each, and the colour key
  as coloured chips; ACTIONS: one fix button per issue). Header: the real name
  only, no icon ("File 02 · NDEF", "Key 0" with a small "master" tag, "SDM
  read counter", "Configuration").
  **Every panel has two zones** (`panel/PanelZones.vue`, classes `.zones`,
  `.zone-info`, `.zone-actions` in `styles.css`):
  - **INFO** at the top: plain labels, values and badges only (`.info-dl`,
    `.info-title`, `.vbadge`), no borders, boxes, hover or anything that looks
    clickable. The only control allowed there is a segmented toggle (`.seg`,
    e.g. Text / Hex).
  - **ACTIONS** in a footer that stays in view: real controls only.
    `ActionButton.vue` is a bordered, filled button with a hover state. If it
    uses a key it shows that key at the right (`KeyMark.vue`, the KEYS panel
    drawing), faded while the button is disabled; Never shows the red seal; the
    reason it is disabled is in the tooltip. When the key it needs is locked
    but known in this window (`knownKeys.ts` `reopenRef`: factory accepted,
    typed, replaced, or how it was unlocked before) it stays enabled and
    unlocks that key on press. With `edit` it looks like an
    editable value (input look, pencil). An inline editor (content, access
    rights, failed-auth counter, SDM test) opens in place of the buttons.
  - Files (`files/`): access rights as R / W / RW / C badges (`FileRules.vue`,
    `rules.ts`), SDM roles (PICC / MAC and their keys), the content
    (`FileContentView.vue`); actions: Unlock Key N (unlock dialog), Write URI,
    Raw bytes (`ContentEditor.vue`), Set up SDM, SDM off, Test SDM
    (`SecureLinkPanel.vue`), Check link, Access rights (`RulesEditor.vue` +
    `AccessPicker.vue`, comm mode Plain / MAC / Full, `LOCK FOREVER` /
    `FREE CHANGE`), Lock forever (the same inline editor with preset
    `lock-forever` on every file, needs the C key unlocked; File 02 also offers
    the guided task), Expert, SDM layout.
  - Keys (`keysui/`): state (factory / own / unknown), last authentication and
    key version (`keyFacts.ts`), the value (masked until Reveal: known in this
    window when the tag accepted the factory key, a typed key or a key set with
    Replace, `state/knownKeys.ts`, memory only; else the saved copy in Your
    keys via `useReveal.ts`, masked again after 20 s), what it grants
    (`KeyOpensList.vue`), its saved copy in Your keys; actions: unlock
    (`UnlockKey.vue`), Replace Key N (inline, `ReplaceKeyEditor.vue`: typed or
    random value, version 0–255 (default current + 1), for Key 1–4 the current
    value's source always shown and overridable (known / factory / Your keys /
    typed), needs Key 0 unlocked; without Your keys only Key 0 asks for
    `NO BACKUP`), Replace all keys, Reveal, Copy, Save to Your keys (the
    separate backup), Version (Your keys opens from the top bar or V).
    A Your keys record holding the factory key is marked by its note
    `factory` (`knownKeys.ts` `isFactoryRecord`), never by version 0.
  - Identity / SDM read counter / configuration: UID, originality signature
    and GetVersion fields; counter value and where it appears; Random ID, LRP,
    failed-auth counter (`chipConfig.ts`, with the `RANDOM UID FOREVER` /
    `LRP FOREVER` / `KEY LOCKOUT RISK` phrases; what the app set is remembered
    per tag for the run, since the tag never reports it).
  Every write started from an inspector runs inside `holdTag()`. Guided tasks
  that ask for the key themselves are marked `asksForKey`. `UnlockKey.vue`
  unlocks one key (factory / Your keys / paste, one attempt per press, one key
  at a time); `AuthDialog` (`openAuth`) shows it in a dialog.
- **Dialogs** (`modals.ts`, `openTask(id, props)` in `state/app.ts`): the six
  guided tasks, `file-expert` (FilePanel: bytes,
  data and rule editors) and `sun-builder` (SunView, "SDM layout"). Closing a
  dialog re-reads the tag; WizardShell's `busy` keeps it from being closed
  meanwhile. Wizards and drawers follow the same INFO / ACTIONS rule: the step
  shows names, values and the step's inputs; Back / Continue sit in a footer
  that stays in view (WizardShell, the Modal footer, the Tag summary footer,
  the Your keys drawer footer).

Text rules: no sentences on the main screen, only names, values and badges,
with the real technical names: File 01 · CC, File 02 · NDEF, File 03 · Data,
Key 0..4, SDM, R / W / RW / C, factory / own / unknown, Random ID, LRP. File
names come from `chip/panel/names.ts` only (`FILE_META` reuses them); every key
is "Key N" (`keyLabel` = `keyShort` in `chip/keys.ts`). A "?"
(`components/Explain.vue` + `lib/glossary.ts`) only on real technical terms
(CC, NDEF, SDM, LRP, Random ID, originality signature), each a definition of
about ten words. An irreversible action keeps ONE short warning line
(`ConfirmDialog` `warning`, `RiskNotice`) and the exact confirmation phrase.

Building blocks: `components/wizard/WizardShell.vue` (stepper frame, sticky
footer), `components/RiskNotice.vue` (one line: info / warning /
irreversible), `components/TaskPage.vue` (task frame inside its dialog, with
Close), `components/VaultUnlock.vue` (unlock "Your keys" in place, without
leaving a task), `lib/plainErrors.ts` (`plainError()`), `chip/panel/names.ts`
(file and right names).

The six guided tasks only orchestrate the existing commands in `lib/api.ts`;
each keeps its helpers in a folder next to it:

- **Tag summary** (`ReadTagTask.vue`): read-only; NDEF, W / C of File 02,
  Key 0, originality, UID, with the raw values on request (Summary / Raw).
Keys in the guided tasks: each needed key is a `read-write-check/KeyNeed.vue`
(which key, when W and RW name different ones, + `KeySource.vue`: Unlocked
session, Known value from `state/knownKeys.ts`, Your keys, factory, paste);
`keyChoice.ts` `openWith()` authenticates (or keeps the unlocked session; if
it was closed meanwhile, e.g. by reading a secure link, reopens it the way it
was opened) and remembers every accepted key (`rememberUnlock`).

- **Write URI** (`WriteLinkTask.vue`, `read-write-check/`): writes one
  URI record and reads it back; never changes settings or keys. Any URI
  (http, tel:, mailto:, custom schemes, IPs); https is only a suggestion.
  Overlap with the SDM offsets (`lib/secureLink.ts` `mirrorStart()`) is a
  warning. The W or the RW key may be used.
- **Set up SDM** (`SecureLinkTask.vue`, `secure-link/`): asks only for the
  keys writing needs now (W, then C if it is another key: two
  authentications in sequence); URL template with any tokens the Rust
  builder accepts (`{PICC} {MAC} {UID} {CTR} {ENC:n} {MACSTART}`, any
  scheme; only "no spaces" is checked in TS, builder errors and warnings are
  shown as they are). Defaults (PICC Key 1, MAC Key 2, CtrRet Key 1, no
  read-counter limit, comm Plain, R Anyone / W·RW·C Key 0) are editable in
  place in the URL step; C Never / Anyone asks for `LOCK FOREVER` /
  `FREE CHANGE`. The test step (optional) asks for the PICC / MAC keys.
- **Replace all keys** (`ProtectKeysTask.vue`, `protect/`): replaces keys 1–4
  then the master key; per row include / skip, new value (random default,
  editable), version and old value. With Your keys each new key is saved there
  first, with resume after an interruption; without it Key 1–4 go through and
  Key 0 needs `NO BACKUP`. Key 0 can also come from a known or pasted value.
- **Lock forever** (`LockForeverTask.vue`, `lock/`): checklist, plan built
  from a fresh read of the link file settings and the link (write, read-write
  and change become never; everything else copied), the C key (`KeyNeed`),
  the `LOCK FOREVER` phrase, read-back. The Done screen shows what was locked, not the tag on the reader now.
- **Check link** (`CheckLinkTask.vue`, `read-write-check/checkLink.ts`):
  offline `sunVerify` with the vault, factory or a typed key; remembers the last
  accepted tap number per UID (localStorage) to spot reused links.

Every command that may change the tag (`ndefWrite`, `fileWrite`,
`fileChangeSettings`, `keyChange`, `config*`, `apduRaw`) notifies
`api.onTagChange` (with `{ keyNo }` for a key change), wherever it was sent
from. The summary then becomes stale (a master key change, LRP or a raw command
also forgets what is known about the keys) and is read again when the chip is
in front, when a dialog opens and when it closes, never in the middle of a
dialog's or the console's work. Set up a secure link refreshes it right after
writing; Lock forever reads the tag on entry and builds its plan, including the
link named in the confirmation, from its own fresh read, which it compares again
just before sending the lock. After a key change a task calls
`useTagSummary().noteKeys()` instead of re-checking, because a check against a
protected tag costs one failed attempt.

The browser demo (`lib/mock.ts`) supports every flow: the "Demo tag" menu
swaps the tag between presets (secure link, blank, simple link, own keys,
locked; file 3 holds a short private note readable with key 2 or 3), "Tap"
simulates a phone reading the tag (the tap counter moves on); `demoControls.tap()`, `failNext(cmd)` and
`liftTagDuringKeyChange(keyNo, moment)` simulate a phone tap and failures.

Expert tools (dialogs): **File expert tools** (per-file settings decoded into a
readable grid, hex + ASCII viewer, editor), **Secure link builder** (template
builder with live offset preview and the resulting ChangeFileSettings, verifier
for a pasted link), **Configuration** (Random ID, LRP, failed-auth counter;
danger zone), **Change key** wizard tied to the vault; the raw **Command
console** is a drawer. GetVersion versions are shown as the datasheet bytes (`30h.00h`).

Danger UX: irreversible actions are in red "Danger zone" cards, show exactly
what will change, and require typing the exact phrase (the same phrase is sent
to Rust as `confirm`).
