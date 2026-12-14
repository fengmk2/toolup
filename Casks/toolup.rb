# .github/scripts/homebrew.sh wrote this file for Toolup 0.6.0. Each release replaces it.
cask "toolup" do
  version "0.6.0"
  sha256 "05cf9aae66845ebe1859d38fe6927cfaf4fd96c42977c698b267b4e3951e05ed"

  url "https://github.com/fengmk2/toolup/releases/download/v#{version}/Toolup-#{version}-macos-universal.zip"
  name "Toolup"
  desc "Install, update and remove developer command-line tools"
  homepage "https://github.com/fengmk2/toolup"

  # The app updates itself from the latest release and installs only updates signed with the
  # release key.
  auto_updates true
  depends_on macos: :sonoma

  app "Toolup.app"

  # The app has no Developer ID signature, so Gatekeeper would stop the copy Homebrew downloaded
  # the first time it opens. Homebrew checked the zip's SHA-256 above.
  postflight_steps do
    run "/usr/bin/xattr", args: ["-dr", "com.apple.quarantine", "{{appdir}}/Toolup.app"]
  end

  zap trash: [
    "~/Library/Application Support/com.fengmk2.toolup",
    "~/Library/Caches/com.fengmk2.toolup",
    "~/Library/HTTPStorages/com.fengmk2.toolup",
    "~/Library/Preferences/com.fengmk2.toolup.plist",
    "~/Library/Saved Application State/com.fengmk2.toolup.savedState",
  ]
end
