#!/bin/sh
# Gives the macOS package its macOS 26 icon: app/icon.icon, an Icon Composer document whose glass,
# dark, clear and tinted looks the system draws itself. NSH packages one PNG (nsh.json's "icon")
# as AppIcon.icns and knows nothing of .icon documents, so run this after
# `nsh package . --target macos -o <out>`:
#
#   scripts/macos-icon.sh app/<out>
#
# It compiles the document into Contents/Resources/Assets.car and names it in Info.plist
# (CFBundleIconName). macOS 26 and later show that icon; older ones keep AppIcon.icns, from
# app/icon.png. The bundle changed, so it signs it again as NSH did (ad hoc, or the same identity)
# and writes the update archive again from it. Needs Xcode 26 or later: its actool compiles .icon
# documents. DEVELOPER_DIR picks another Xcode.
set -eu

out=${1:?usage: scripts/macos-icon.sh <the directory nsh package wrote>}
root=$(cd "$(dirname "$0")/.." && pwd)
doc="$root/app/icon.icon"

bundle=$(find "$out" -maxdepth 1 -name '*.app' | head -n 1)
[ -n "$bundle" ] || { echo "no .app in $out" >&2; exit 1; }

xcode=$(xcodebuild -version | sed -n 's/^Xcode \([0-9]*\).*/\1/p')
if [ "${xcode:-0}" -lt 26 ]; then
  echo "Xcode ${xcode:-?} cannot compile $doc: it needs Xcode 26 or later" >&2
  exit 1
fi

plist="$bundle/Contents/Info.plist"
minimum=$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$plist" 2>/dev/null || echo 11.0)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

xcrun actool "$doc" --compile "$work" --platform macosx --minimum-deployment-target "$minimum" \
  --app-icon icon --output-partial-info-plist "$work/partial.plist" > "$work/actool.log" 2>&1 \
  || { cat "$work/actool.log" >&2; exit 1; }
cp "$work/Assets.car" "$bundle/Contents/Resources/Assets.car"
/usr/libexec/PlistBuddy -c 'Delete :CFBundleIconName' "$plist" 2>/dev/null || true
/usr/libexec/PlistBuddy -c 'Add :CFBundleIconName string icon' "$plist"
echo "Gave $bundle the icon of app/icon.icon (Xcode $xcode)"

# Sign it again the way NSH signed it. An unsigned bundle stays unsigned.
details=$(codesign --display --verbose=2 "$bundle" 2>&1 || true)
case "$details" in
  *"not signed"*) echo "$bundle is not signed: left so"; exit 0 ;;
  *"Signature=adhoc"*) identity=- ;;
  *) identity=$(printf '%s\n' "$details" | sed -n 's/^Authority=//p' | head -n 1) ;;
esac
if [ "$identity" = - ]; then
  codesign --force --sign - --preserve-metadata=identifier,entitlements,requirements,flags,runtime "$bundle"
else
  codesign --force --sign "$identity" --timestamp --preserve-metadata=identifier,entitlements,requirements,flags,runtime "$bundle"
fi
codesign --verify --deep --strict "$bundle"
echo "Signed it again ($identity)"

# The archive an installed app updates itself from holds the bundle: NSH wrote it from the bundle
# as it was, so write it again, the same way (Toolup.app/ at its top, no AppleDouble files).
for archive in "$out"/*-macos-*.tar.gz; do
  [ -e "$archive" ] || continue
  COPYFILE_DISABLE=1 tar -C "$(dirname "$bundle")" -czf "$archive" "$(basename "$bundle")"
  echo "Wrote $archive again"
done
