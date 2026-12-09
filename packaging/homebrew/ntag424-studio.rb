# Homebrew cask. Lives in the tap repo orls0xF/homebrew-tap as Casks/ntag424-studio.rb.
# Version and sha256 are filled by the release workflow (.github/workflows/release.yml).
cask "ntag424-studio" do
  version "0.1.0"
  sha256 "__SHA256_DMG__"

  url "https://github.com/orls0xF/ntag424-studio/releases/download/v#{version}/NTAG.424.Studio_#{version}_universal.dmg"
  name "NTAG 424 Studio"
  desc "Inspect and configure NXP NTAG 424 DNA NFC tags (unofficial)"
  homepage "https://github.com/orls0xF/ntag424-studio"

  app "NTAG 424 Studio.app"

  zap trash: [
    "~/Library/Application Support/io.github.orls0xf.ntag424studio",
    "~/Library/Caches/io.github.orls0xf.ntag424studio",
    "~/Library/WebKit/io.github.orls0xf.ntag424studio",
  ]

  caveats <<~EOS
    NTAG 424 Studio is not signed by Apple, so macOS blocks the first launch.
    Open System Settings > Privacy & Security and click "Open Anyway".
  EOS
end
