#!/usr/bin/env bash
# Writes the Homebrew tap's two files for a release, from the release's SHA256SUMS:
#
#   Formula/toolup.rb  the terminal app, for macOS and Linux on both processors
#   Casks/toolup.rb    the desktop app for macOS
#
#   .github/scripts/homebrew.sh <version> <SHA256SUMS> <output directory>
#
# The tap is this repository (rfcs/0002): `brew tap fengmk2/toolup https://github.com/fengmk2/toolup`.
set -euo pipefail

if [ "$#" -ne 3 ]; then
    echo "usage: $0 <version> <SHA256SUMS> <output directory>" >&2
    exit 2
fi
version="$1"
sums="$2"
out="$3"
repository=fengmk2/toolup
base="https://github.com/$repository/releases/download/v$version"
desc="Install, update and remove developer command-line tools"

# The SHA-256 that SHA256SUMS gives a file, or a failure that names the file.
sum() {
    local found
    found=$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' "$sums")
    if ! printf '%s' "$found" | grep -Eq '^[0-9a-f]{64}$'; then
        echo "$sums has no SHA-256 for $1" >&2
        return 1
    fi
    printf '%s' "$found"
}

macos_arm=$(sum "toolup-tui-$version-macos-aarch64.tar.gz")
macos_intel=$(sum "toolup-tui-$version-macos-x86_64.tar.gz")
linux_arm=$(sum "toolup-tui-$version-linux-aarch64.tar.gz")
linux_intel=$(sum "toolup-tui-$version-linux-x86_64.tar.gz")
app=$(sum "Toolup-$version-macos-universal.zip")

mkdir -p "$out/Formula" "$out/Casks"

cat > "$out/Formula/toolup.rb" <<EOF
# .github/scripts/homebrew.sh wrote this file for Toolup $version. Each release replaces it.
class Toolup < Formula
  desc "$desc"
  homepage "https://github.com/$repository"
  version "$version"
  license "MIT"

  on_macos do
    depends_on macos: :sonoma

    on_arm do
      url "$base/toolup-tui-$version-macos-aarch64.tar.gz"
      sha256 "$macos_arm"
    end
    on_intel do
      url "$base/toolup-tui-$version-macos-x86_64.tar.gz"
      sha256 "$macos_intel"
    end
  end

  on_linux do
    on_arm do
      url "$base/toolup-tui-$version-linux-aarch64.tar.gz"
      sha256 "$linux_arm"
    end
    on_intel do
      url "$base/toolup-tui-$version-linux-x86_64.tar.gz"
      sha256 "$linux_intel"
    end
  end

  def install
    # The executable finds the app's bundle in nsh/ beside it, also when started through a link.
    libexec.install "toolup", "nsh"
    bin.install_symlink libexec/"toolup"
  end

  test do
    require "pty"
    require "io/console"

    # The app runs only in a terminal: start it in one, wait for its first tab, and quit it.
    output = +""
    PTY.spawn(bin/"toolup") do |reader, _writer, pid|
      reader.winsize = [40, 120]
      deadline = Time.now + 60
      until output.include?("Installed") || Time.now > deadline
        begin
          output << reader.read_nonblock(65_536)
        rescue IO::WaitReadable
          reader.wait_readable(0.5)
        rescue Errno::EIO, EOFError
          break
        end
      end
      Process.kill("TERM", pid)
      begin
        loop { output << reader.readpartial(65_536) }
      rescue Errno::EIO, EOFError
        nil
      end
      Process.wait(pid)
      assert_equal 0, \$CHILD_STATUS.exitstatus
    end
    assert_includes output, "Installed"
  end
end
EOF

cat > "$out/Casks/toolup.rb" <<EOF
# .github/scripts/homebrew.sh wrote this file for Toolup $version. Each release replaces it.
cask "toolup" do
  version "$version"
  sha256 "$app"

  url "https://github.com/$repository/releases/download/v#{version}/Toolup-#{version}-macos-universal.zip"
  name "Toolup"
  desc "$desc"
  homepage "https://github.com/$repository"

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
EOF

echo "Wrote $out/Formula/toolup.rb and $out/Casks/toolup.rb for $version"
