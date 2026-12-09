#!/bin/sh
# Fetches Microsoft.Management.Deployment.winmd, the metadata of WinGet's COM interface, into a
# directory.
#
# Microsoft ships the file in the NuGet package Microsoft.WindowsPackageManager.ComInterop
# (MIT license).
#
#   sh fetch-winmd.sh <directory>
set -eu

version="1.29.380"
# SHA-256 of the package file.
sha256="09656d66cf4f5d101ea4ed3fedb0733ca76fa224dfe6ad758be247903e9de696"

dir="${1:?usage: fetch-winmd.sh <directory>}"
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
if [ "$actual" != "$sha256" ]; then
  echo "package SHA-256 is $actual, expected $sha256" >&2
  exit 1
fi

unzip -q "$package" -d "$work/package"
winmd=$(find "$work/package" -name 'Microsoft.Management.Deployment.winmd' | head -1)
if [ -z "$winmd" ]; then
  echo "the package has no Microsoft.Management.Deployment.winmd" >&2
  exit 1
fi

mkdir -p "$dir"
cp "$winmd" "$dir/Microsoft.Management.Deployment.winmd"
echo "metadata: ${winmd#"$work/package/"} ($(wc -c < "$winmd" | tr -d ' ') bytes) -> $dir"
