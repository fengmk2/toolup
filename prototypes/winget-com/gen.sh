#!/bin/sh
# Writes src/bindings.rs: Rust bindings for WinGet's COM interface.
#
# They come from Microsoft.Management.Deployment.winmd, a metadata file that Microsoft ships in
# the NuGet package Microsoft.WindowsPackageManager.ComInterop (MIT license).
#
#   sh gen.sh                           # writes src/bindings.rs
#   OUT=/tmp/bindings.rs sh gen.sh      # writes somewhere else
set -eu

version="1.29.380"
# SHA-256 of the package file. Empty: print the hash instead of checking it.
sha256=""

here=$(cd "$(dirname "$0")" && pwd)
out="${OUT:-$here/src/bindings.rs}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

package="$work/cominterop.nupkg"
curl -fsSL -o "$package" \
  "https://api.nuget.org/v3-flatcontainer/microsoft.windowspackagemanager.cominterop/$version/microsoft.windowspackagemanager.cominterop.$version.nupkg"

if command -v sha256sum >/dev/null; then
  actual=$(sha256sum "$package" | cut -d' ' -f1)
else
  actual=$(shasum -a 256 "$package" | cut -d' ' -f1)
fi
if [ -z "$sha256" ]; then
  echo "package SHA-256: $actual (not checked)"
elif [ "$actual" != "$sha256" ]; then
  echo "package SHA-256 is $actual, expected $sha256" >&2
  exit 1
fi

unzip -q "$package" -d "$work/package"
winmd=$(find "$work/package" -name 'Microsoft.Management.Deployment.winmd' | head -1)
if [ -z "$winmd" ]; then
  echo "the package has no Microsoft.Management.Deployment.winmd" >&2
  exit 1
fi
echo "metadata: ${winmd#"$work/package/"} ($(wc -c < "$winmd" | tr -d ' ') bytes)"

cargo run --quiet --manifest-path "$here/gen/Cargo.toml" -- "$winmd" "$out" "$@"
