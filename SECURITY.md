# Security policy

NTAG 424 Studio handles AES tag keys and writes to tags in ways that can be
irreversible, so security bugs matter here.

## Reporting a vulnerability

Please report it privately through GitHub: **Security → Report a
vulnerability** on this repository. Do not open a public issue.

Useful to include:

- what is affected (protocol code, key vault, IPC between UI and core, …);
- steps to reproduce, ideally with scripted APDUs instead of a real tag;
- the impact you expect (key disclosure, an unintended irreversible write, …).

## Scope

In scope: the Rust core (`src-tauri/src`), the vault file format, the Tauri
configuration and capabilities, and anything in the UI that could leak a key or
start a write without the intended confirmation.

Out of scope: the NTAG 424 DNA chip itself and NXP's documents and tools, and
attacks that need full control of the user's computer.

## Supported versions

The project is in alpha; only the latest `main` gets fixes.
