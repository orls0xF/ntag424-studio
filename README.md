# NTAG 424 Studio

[![CI](https://github.com/orls0xF/ntag424-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/orls0xF/ntag424-studio/actions/workflows/ci.yml)

A desktop developer tool to inspect and configure **NXP NTAG 424 DNA** NFC tags
through a PC/SC reader: files and access rights, AES keys, SUN/SDM (Secure
Unique NFC) links, tag configuration and raw APDUs, with an encrypted key vault.

> **Unofficial tool.** Not affiliated with, sponsored or endorsed by NXP
> Semiconductors. NTAG is a trademark of NXP B.V.

![Overview](docs/screenshots/overview.png)

## Status

**Alpha.** The protocol code is checked against the worked examples in NXP
application note AN12196 (EV2 authentication, secure messaging, ChangeKey,
ChangeFileSettings, SUN) using scripted APDUs, but the app has **not yet been
validated end to end on real hardware**. Use spare tags.

## ⚠️ Read this before touching a real tag

Some NTAG 424 DNA operations **cannot be undone**:

- setting an access right to `F` (never), especially **Change**: the file
  settings are frozen forever;
- enabling **Random ID** or **LRP mode**;
- losing a key: if key 0 is lost, no key can ever be changed again.

Each one asks you to type an exact confirmation phrase. The Rust core also
refuses it unless the call explicitly allows that effect, so no button or bug can
trigger it by default.

| Operation | Phrase |
|---|---|
| Set Change access to `F` | `LOCK FOREVER` |
| Set Change access to `E` (anyone can change the settings) | `FREE CHANGE` |
| Failed-authentication counter with a very low limit or no decrement | `KEY LOCKOUT RISK` |
| Enable Random ID | `RANDOM UID FOREVER` |
| Enable LRP mode | `LRP FOREVER` |
| Change a key without saving it to an unlocked vault | `NO BACKUP` (Key 0 only) |
| Send ChangeKey / ChangeFileSettings / SetConfiguration from the raw console | `RAW RISK` |
| Turn off chained WriteData in MAC/Full mode (SetConfiguration 04h) | `NO CHAINED WRITE` |

Key changes are verified by authenticating with the new key. With "Your keys"
unlocked they are also **save-first**: the new key is written to the vault as
*pending* before the tag is touched. Without it the new value is only shown in
the key panel (copy it, or use "Save to Your keys" later).

This software is provided "as is", without warranty of any kind (see
[LICENSE](LICENSE)). You are responsible for what you write to your tags. Only
use it on tags you own or are authorised to manage.

## Features

- **One screen that shows the chip**: the antenna, the UID, the tap counter,
  the three files (File 01 · CC, File 02 · NDEF, File 03 · Data) with their
  access rights as contact pads in the colour of the key they need, the five
  keys, and copper traces from each key to every right it grants. Click any
  part for details and actions; point at a key to light its traces. Unlock one
  key at a time to see what only it can read. Guided tasks (write a simple
  link, set up a secure link, protect with keys, lock forever, check a link)
  open as dialogs over the chip.
- **Identity**: UID, GetVersion decoding, NXP originality signature check.
- **File expert tools**: decoded settings of files 01/02/03 (access rights, communication
  mode, SDM offsets), hex + ASCII viewer, data editor, ChangeFileSettings editor
  with a byte-level preview and diff.
- **SUN / SDM**: build a URL template with placeholders such as `{PICC}` and
  `{MAC}`; the app computes every offset and the matching file settings.
  Offline verifier for scanned links (decrypts PICCData, checks the CMAC and the
  counter), AES or LRP.
- **Keys**: unlock (authenticate) one key at a time, AES or LRP (picked
  automatically), guided change-key flow tied to the vault.
- **Configuration**: Random ID, LRP mode (AES / LRP shown), failed-authentication counter (danger zone).
- **Vault**: keys stored per tag UID in a file encrypted with your password
  (Argon2id + AES-256-GCM), history of every key, backup, auto-lock.
- **APDU Console** and a live **APDU log** of everything sent to the tag.
- **Browser demo**: run the UI in a normal browser against a simulated tag.

## Install

Download the `.dmg` (macOS), setup `.exe` (Windows) or `.AppImage` (Linux) from the [Releases](https://github.com/orls0xF/ntag424-studio/releases), or on macOS:

```sh
brew install --cask orls0xF/tap/ntag424-studio   # macOS (universal, not signed: first launch via
                                                 # System Settings > Privacy & Security > Open Anyway)
```

Linux: download the `.AppImage` from the GitHub release, `chmod +x` it and run
it (`pcscd` must be running). See [packaging/README.md](packaging/README.md).

## Requirements

- A PC/SC NFC reader (developed with an ACS ACR1252) and NTAG 424 DNA tags.
- [Rust](https://www.rust-lang.org/tools/install) (stable), Node.js and
  [pnpm](https://pnpm.io/).
- The [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for
  your OS.
- PC/SC: built into macOS and Windows. On Linux install `pcscd` and the
  `libpcsclite` development package (for example
  `sudo apt install pcscd libpcsclite-dev`).

## Getting started

```sh
pnpm install
pnpm tauri dev        # run the desktop app
pnpm tauri build      # build an installable app
```

UI only, with a simulated tag (no reader needed):

```sh
pnpm dev              # then open http://localhost:1420 (the "Demo" menu swaps the simulated tag)
```

Checks (the same ones CI runs on every push and pull request):

```sh
pnpm build                                   # type check + frontend build
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

A small set of Rust tests replays the AN12196 vectors and the safety guards
against scripted APDUs, never a real reader or tag. Security issues: see
[SECURITY.md](SECURITY.md).

## How it works

The Rust core (`src-tauri/src`) implements the NTAG 424 DNA protocol on top of
PC/SC: AES and LRP secure messaging (`ntag/session.rs`, `ntag/lrp.rs`), tag commands
(`ntag/commands.rs`), settings and NDEF encoding (`ntag/model.rs`,
`ntag/ndef.rs`), SUN templates and verification (`ntag/sun.rs`), the reader
(`reader.rs`) and the vault (`vault.rs`). The Vue 3 UI (`src`) calls it through
Tauri commands. Key material is handled in Rust; it only appears in the UI
when you type, generate or reveal a key.

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for the full contract,
protocol notes and the vault file format.

References: NXP NT4H2421Gx data sheet (NTAG 424 DNA) and application note
AN12196 *NTAG 424 DNA and NTAG 424 DNA TagTamper features and hints*.

## License

[Apache License 2.0](LICENSE). See [NOTICE](NOTICE).
