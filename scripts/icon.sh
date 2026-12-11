#!/bin/sh
# Draws the app's icon, app/icon.svg, into app/icon.png, 1024 by 1024. nsh.json's "icon" names the
# PNG, and NSH turns it into each system's icon. Run it after editing the SVG and commit both.
#
# It draws with headless Chrome, which keeps the transparent corners and the shadow. CHROME
# names another Chrome or Chromium executable.
set -eu
cd "$(dirname "$0")/.."

chrome=${CHROME:-"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"}
profile=$(mktemp -d)
trap 'rm -rf "$profile"' EXIT

for name in icon; do
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
    --user-data-dir="$profile" --default-background-color=00000000 --window-size=1024,1024 \
    --screenshot="$PWD/app/$name.png" "file://$PWD/app/$name.svg" > /dev/null 2>&1
  echo "Drew app/$name.png"
done
