# Packaging

**Release button:** GitHub → Actions → **Release** → *Run workflow* → type the
version (e.g. `0.2.0`). `.github/workflows/release.yml` then sets the version,
tags it, adds the changes since the previous version to `CHANGELOG.md`
(also used as the release notes), builds and publishes:

| File | Platform |
|---|---|
| `NTAG.424.Studio_<v>_universal.dmg` | macOS (Apple Silicon + Intel), not signed |
| `NTAG.424.Studio_<v>_x64-setup.exe` | Windows |
| `NTAG.424.Studio_<v>_amd64.AppImage` | Linux |

macOS builds are not signed: the first launch needs System Settings > Privacy &
Security > Open Anyway.
