#!/usr/bin/env bash
# Writes the Scoop bucket's two manifests for a release, from the release's SHA256SUMS:
#
#   bucket/toolup.json      the terminal app, as the command `toolup`
#   bucket/toolup-app.json  the desktop app, with a shortcut in the Start menu and off PATH
#
#   .github/scripts/scoop.sh <version> <SHA256SUMS> <output directory>
#
# The bucket is this repository (rfcs/0002): `scoop bucket add toolup https://github.com/fengmk2/toolup`.
# Neither app updates itself under Scoop: `scoop update` installs the next release.
# The jq programs below are in single quotes: their $names are jq's.
# shellcheck disable=SC2016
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

tui=$(sum "toolup-tui-$version-windows-x86_64.zip")
app=$(sum "Toolup-$version-windows-x86_64.zip")

mkdir -p "$out/bucket"

# $1 the manifest's file, $2 its description, $3 the zip, $4 its SHA-256, then jq's own arguments
# and the fields the app adds.
manifest() {
    local file="$1" what="$2" zip="$3" hash="$4"
    shift 4
    jq -n \
        --arg note ".github/scripts/scoop.sh wrote this file for Toolup $version. Each release replaces it." \
        --arg version "$version" \
        --arg description "$what" \
        --arg homepage "https://github.com/$repository" \
        --arg url "$base/$zip" \
        --arg hash "$hash" \
        "$@" > "$out/bucket/$file"
}

manifest toolup.json "$desc. The terminal app." "toolup-tui-$version-windows-x86_64.zip" "$tui" '{
    "##": $note,
    version: $version,
    description: $description,
    homepage: $homepage,
    license: "MIT",
    architecture: { "64bit": { url: $url, hash: $hash } },
    extract_dir: "Toolup",
    bin: "toolup.exe"
}'

manifest toolup-app.json "$desc. The desktop app." "Toolup-$version-windows-x86_64.zip" "$app" '{
    "##": $note,
    version: $version,
    description: $description,
    homepage: $homepage,
    license: "MIT",
    architecture: { "64bit": { url: $url, hash: $hash } },
    extract_dir: "Toolup",
    shortcuts: [["Toolup.exe", "Toolup"]]
}'
