# Packaging

**Release button:** GitHub → Actions → **Release** → *Run workflow* → type the
version (e.g. `0.2.0`). `.github/workflows/release.yml` then sets the version,
tags it, builds macOS (universal `.dmg`, not signed), Windows (`.msi`, setup
`.exe`) and Linux (`.AppImage`), publishes the release, updates the Homebrew
tap and opens the winget PR. The repository must be public for the downloads.

| Channel | Source here | Updated by the workflow when this secret is set |
|---|---|---|
| Homebrew | `homebrew/ntag424-studio.rb` | `TAP_DEPLOY_KEY`: SSH deploy key with write access on `orls0xF/homebrew-tap` (set up) |
| winget | `winget/*.yaml` | `WINGET_TOKEN`: classic PAT, `public_repo` + `workflow`; needs a fork of `microsoft/winget-pkgs` |
| Linux | — | attached to the release |

One-time setup before the first public release:

1. Done: public repo `orls0xF/homebrew-tap` with a write deploy key whose
   private half is the `TAP_DEPLOY_KEY` secret here.
2. Fork `microsoft/winget-pkgs` and add the `WINGET_TOKEN` secret.
3. winget needs the first version submitted by hand: after the first release run
   `packaging/update.sh <version>` and `wingetcreate submit packaging/winget`.
   Later versions go through the workflow.
