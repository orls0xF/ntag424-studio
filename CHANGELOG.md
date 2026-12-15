# Changelog

## v0.1.6 — 2026-12-15

- Files that only another known key can read are read by themselves: for example file 03 (Read: key 2) of a new tag shows its content at once. Studio opens that key for a moment, reads, and unlocks key 0 again. Content read with a known key stays shown when that key is locked again.

## v0.1.5 — 2026-12-15

- When a tag is placed, the factory key is tried on every key, not only key 0: the chip shows at once which keys are still factory and which are its own, and key 0 stays unlocked when it is the factory key. One attempt per key and per tag, never repeated (Settings › Keys to turn it off).

## v0.1.4 — 2026-12-15

- Key 0 unlocks by itself with the factory key when a tag is placed: one attempt per tag, never repeated after a refusal (Settings › Keys to turn it off).
- Settings follow the platform: a separate window opened from the app menu (macOS: NTAG 424 Studio › Settings…, Cmd+,; Windows and Linux: File › Settings…, Ctrl+,). The settings button left the top bar (it stays in the browser demo, which has no menu bar).
- Native menu bar with Edit (cut, copy, paste, undo) and Window menus.

## v0.1.3 — 2026-12-15

- Fix: Read_Sig failed on real tags. A real NTAG 424 DNA answers it with status `91 90` (plain and in a session, MAC over return code `90`); it is now accepted, the browser demo answers the same way, and a hardware check runs with `cargo run --example hw_read_sig`.
- Docs: [How to set up SUN / SDM on an NTAG 424 DNA](docs/SUN-SDM-GUIDE.md).

## v0.1.2 — 2026-12-10

- README: TAMPER FOREVER in the safety table, TagTamper data sheet reference
- TagTamper (NT4H2421Tx): GetTTStatus, Tag Tamper configuration and TTStatus mirroring in SDM/SUN

## v0.1.1 — 2026-12-09

- Branding: logo (antenna + chip + five key contacts), app icons for all platforms, favicon and top bar mark, README banner/social preview; README rewritten (download table, status, features, safety, build)

## v0.1.0 — first release

Alpha: checked against NXP vectors and in the browser demo, not yet end to end on hardware.

- One screen that draws the chip: files 01/02/03 with access rights as pads, the five keys with their state, copper traces from each key to what it grants.
- Unlock any key (factory, typed, known, Your keys; AES and LRP; first/non-first, PCDcap2) and see its value; replace keys inline or all at once (versions, values, old values editable).
- Files: content and raw bytes, NDEF editor (URI, text, raw records, ID, UTF-16), access rights and comm mode, raw ChangeFileSettings, lock forever.
- SUN/SDM: URL with {PICC} {MAC} {UID} {CTR} {ENC:n} anywhere, every SDM setting editable, test and verify links (AES and LRP), read counter and limit.
- Configuration: Random ID, LRP, failed-auth counter, secure messaging and HW options, any SetConfiguration option.
- Console: raw APDUs and native commands inside the session (Plain / MAC / Full); command log.
- Your keys: encrypted key file (Argon2id + AES-256-GCM), save-first key changes, backup, auto-lock.
- Irreversible operations ask for a typed phrase and are refused by the Rust core without an explicit permission.
- Settings, light/dark theme, browser demo with simulated tags.
