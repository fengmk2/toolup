#!/bin/sh
# Draws the app's icons, app/icon.svg and app/icon-macos.svg, into 1024 by 1024 PNGs beside them.
# nsh.json's "icon" names the PNGs, and NSH turns them into each system's icon. Run it after
# editing an SVG and commit the SVG and its PNG.
#
# It draws with headless Chrome, which keeps the transparent corners and the shadow. CHROME
# names another Chrome or Chromium executable.
set -eu
cd "$(dirname "$0")/.."

chrome=${CHROME:-"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"}
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT

for name in icon icon-macos; do
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --user-data-dir="$profile" --default-background-color=00000000 --window-size=1024,1024 \
    --screenshot="$PWD/app/$name.png" "file://$PWD/app/$name.svg" > /dev/null 2>&1
  echo "Drew app/$name.png"
done
