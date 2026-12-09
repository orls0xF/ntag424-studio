# Packaging

Installers are built by `.github/workflows/release.yml` when a tag `vX.Y.Z` is
pushed (it must match `version` in `src-tauri/tauri.conf.json`). The workflow
creates a **draft** release; nothing is public until it is published by hand.

| Channel | File | Where it goes |
|---|---|---|
| Homebrew | `homebrew/ntag424-studio.rb` | `Casks/` of the tap repo `orls0xF/homebrew-tap` |
| winget | `winget/*.yaml` | PR to `microsoft/winget-pkgs` under `manifests/o/orls0xF/NTAG424Studio/<version>/` |
| Linux | `.AppImage` | attached to the GitHub release |

Steps for a release (the repository must be public, or the downloads fail):

1. Bump `version` in `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`.
2. `git tag v0.1.0 && git push origin v0.1.0`, wait for the Release workflow.
3. Check the draft release on GitHub and publish it.
4. `packaging/update.sh 0.1.0` fills versions and SHA-256 here.
5. Copy the cask to the tap repo; submit the winget manifests
   (`wingetcreate submit packaging/winget`).

macOS builds are not signed: the first launch needs System Settings > Privacy &
Security > Open Anyway.
