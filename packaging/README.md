# Packaging

**Release button:** GitHub → Actions → **Release** → *Run workflow* → type the
version (e.g. `0.2.0`). `.github/workflows/release.yml` then sets the version,
tags it, builds and publishes:

| File | Platform |
|---|---|
| `NTAG.424.Studio_<v>_universal.dmg` | macOS (Apple Silicon + Intel), not signed |
| `NTAG.424.Studio_<v>_x64-setup.exe` | Windows |
| `NTAG.424.Studio_<v>_amd64.AppImage` | Linux |

It also updates `Casks/ntag424-studio.rb` in the Homebrew tap
`orls0xF/homebrew-tap` (from `homebrew/ntag424-studio.rb`), through the SSH
deploy key in the `TAP_DEPLOY_KEY` secret.

macOS builds are not signed: the first launch needs System Settings > Privacy &
Security > Open Anyway.
