#!/usr/bin/env bash
# After a release is published: fills version and SHA-256 into the Homebrew
# cask and the winget manifests from the release assets.
#   packaging/update.sh 0.1.0
set -euo pipefail
v="${1:?usage: packaging/update.sh <version>}"
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
gh release download "v$v" --repo orls0xF/ntag424-studio --dir "$tmp" \
  --pattern "*_universal.dmg" --pattern "*_x64-setup.exe"
dmg="$(shasum -a 256 "$tmp"/*_universal.dmg | cut -d' ' -f1)"
exe="$(shasum -a 256 "$tmp"/*_x64-setup.exe | cut -d' ' -f1)"
sed -i '' -E "s/^  version \".*\"/  version \"$v\"/; s/^  sha256 \".*\"/  sha256 \"$dmg\"/" "$here/homebrew/ntag424-studio.rb"
for f in "$here"/winget/*.yaml; do
  sed -i '' -E "s/^PackageVersion: .*/PackageVersion: $v/; s#download/v[^/]+/NTAG\.424\.Studio_[^_]+_x64-setup\.exe#download/v$v/NTAG.424.Studio_${v}_x64-setup.exe#; s/^    InstallerSha256: .*/    InstallerSha256: $exe/" "$f"
done
echo "Updated to $v (dmg $dmg, exe $exe)"
