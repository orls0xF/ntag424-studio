<p align="center">
  <img src="docs/brand/banner.png" alt="NTAG 424 Studio" width="860" />
</p>

<p align="center">
  <a href="https://github.com/orls0xF/ntag424-studio/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/orls0xF/ntag424-studio?include_prereleases&label=release&color=d08e52"></a>
  <a href="https://github.com/orls0xF/ntag424-studio/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/orls0xF/ntag424-studio/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-555">
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/license-Apache--2.0-555"></a>
</p>

A free, open-source desktop app to inspect and configure **NXP NTAG 424 DNA**
and **NTAG 424 DNA TagTamper** NFC tags with a PC/SC reader (macOS, Windows,
Linux). It draws the chip on one screen (files, access rights, the five
keys and what each one opens) and lets you do everything the chip allows:
keys, files, SUN/SDM links, AES and LRP, configuration and raw APDUs.

> **Unofficial tool.** Not affiliated with, sponsored or endorsed by NXP
> Semiconductors. NTAG is a trademark of NXP B.V.

![NTAG 424 Studio](docs/screenshots/overview.png)

## Download

Get the latest build from **[Releases](https://github.com/orls0xF/ntag424-studio/releases/latest)**
([changelog](CHANGELOG.md)):

| System | File | Note |
|---|---|---|
| macOS (Apple Silicon + Intel) | `.dmg` | Not signed: first launch via System Settings › Privacy & Security › **Open Anyway** |
| Windows | setup `.exe` | |
| Linux | `.AppImage` | `chmod +x`, and `pcscd` must be running |

You need a PC/SC NFC reader (developed with an ACS ACR1252) and NTAG 424 DNA tags.

## Status

**Alpha.** The protocol code is checked against NXP's published vectors (AN12196
for AES, AN12304/AN12321 for LRP) with scripted APDUs and in the browser demo,
but **not yet end to end on real hardware** (authentication and Read_Sig are
checked on a real NTAG 424 DNA with an ACR1252). Use spare tags.

New to SUN/SDM? Read the guide:
**[How to set up SUN / SDM on an NTAG 424 DNA](docs/SUN-SDM-GUIDE.md)**.

## What it does

- **The chip on one screen**: UID, SDM read counter, files 01 · CC, 02 · NDEF,
  03 · Data with their access rights as pads in the colour of the key they need,
  the five keys, and traces from each key to what it grants. Click any part for
  its details and actions.
- **Keys**: unlock any key (factory, typed, already known, or from Your keys;
  AES or LRP; first / non-first; PCDcap2), see its value, replace one inline or
  all at once (values, versions and old values editable).
- **Files**: content as text / hex, raw bytes, NDEF editor (URI, text, raw
  records, ID, UTF-16), access rights and comm mode, raw ChangeFileSettings,
  lock forever.
- **SUN / SDM**: type the URL with `{PICC}` `{MAC}` `{UID}` `{CTR}` `{ENC:n}`
  wherever you want; every SDM setting is editable; test and verify links (AES
  and LRP), read counter and its limit.
- **NTAG 424 DNA TagTamper**: tamper loop on the chip (now / ever opened), turn
  detection on, who may read it, and the status in SUN links (`{TT}`, encrypted or plain).
- **Configuration**: Random ID, LRP, failed-auth counter, secure messaging and
  HW options, or any SetConfiguration option as bytes.
- **Console**: raw APDUs, and native commands inside the session (Plain / MAC /
  Full); a live log of everything sent to the tag.
- **Your keys**: an optional encrypted key file (Argon2id + AES-256-GCM), key
  history, save-first key changes, backup, auto-lock.
- **Settings** in their own window, from the app menu (**Cmd+,** on macOS, **Ctrl+,** on Windows and Linux); light / dark theme; a browser demo with simulated tags.
- **Factory keys found by themselves**: when a tag is placed, the factory key is tried once on each of the five keys, so the chip shows at once which keys are still factory, and key 0 stays unlocked (one attempt per key and per tag, never repeated; off in Settings).

## ⚠️ Before touching a real tag

Some operations **cannot be undone**. Each asks you to type a phrase, and the
Rust core refuses it unless the call explicitly allows that effect, so no button
or bug can trigger it by default.

| Operation | Phrase |
|---|---|
| Change access to `F` (settings frozen forever) | `LOCK FOREVER` |
| Change access to `E` (anyone can change the settings) | `FREE CHANGE` |
| Failed-auth counter with a very low limit or no decrement | `KEY LOCKOUT RISK` |
| Enable Random ID | `RANDOM UID FOREVER` |
| Enable LRP mode | `LRP FOREVER` |
| Replace Key 0 without saving it to Your keys | `NO BACKUP` |
| ChangeKey / ChangeFileSettings / SetConfiguration from the console | `RAW RISK` |
| Turn off chained WriteData in MAC/Full mode (SetConfiguration 04h) | `NO CHAINED WRITE` |
| Turn on Tag Tamper detection (TagTamper tags) | `TAMPER FOREVER` |

A replaced key is verified by unlocking with it (optional in Settings). With
Your keys unlocked it is saved there first, as *pending*, before the tag is
touched. If Key 0 is lost, no key can ever be changed again.

Provided "as is", without warranty (see [LICENSE](LICENSE)). Only use it on tags
you own or are authorised to manage.

## Build from source

Needs [Rust](https://www.rust-lang.org/tools/install) (stable), Node.js,
[pnpm](https://pnpm.io/) and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).
PC/SC is built into macOS and Windows; on Linux install `pcscd` and
`libpcsclite-dev`.

```sh
pnpm install
pnpm tauri dev        # run the desktop app
pnpm tauri build      # build an installer
pnpm dev              # UI only, simulated tag, http://localhost:1420
```

Checks (as in CI):

```sh
pnpm build
cd src-tauri && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

Releases are built by the **Release** workflow (Actions → Release → Run
workflow); see [packaging/README.md](packaging/README.md).

## How it works

The Rust core (`src-tauri/src`) speaks NTAG 424 DNA over PC/SC: AES and LRP
authentication and secure messaging (`ntag/session.rs`, `ntag/lrp.rs`), tag
commands (`ntag/commands.rs`), settings and NDEF encoding (`ntag/model.rs`,
`ntag/ndef.rs`), SUN templates and verification (`ntag/sun.rs`), the reader
(`reader.rs`) and the key file (`vault.rs`). The Vue 3 UI (`src`) calls it
through Tauri commands.

More: [docs/SUN-SDM-GUIDE.md](docs/SUN-SDM-GUIDE.md) (set up and verify SUN links) ·
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (commands, protocol notes,
key file format) · [docs/DESIGN.md](docs/DESIGN.md) (visual language) ·
[SECURITY.md](SECURITY.md).

References: NXP NT4H2421Gx (NTAG 424 DNA) and NT4H2421Tx (TagTamper) data sheets, AN12196, AN12304, AN12321.

## License

[Apache License 2.0](LICENSE) · [NOTICE](NOTICE)
