#!/bin/sh
# Toolup's version. Seven places hold it, and a release keeps them equal:
#
#   app/nsh.json                       "version", next to "build", the number NSH compares to
#                                      tell a newer package from an older one, and the version
#                                      its "dependencies" require of toolup-native: NSH matches
#                                      the module's version against it, and a requirement
#                                      without a pre-release (or none, which is "*") accepts no
#                                      version such as 0.4.0-rc.1
#   app/nsh.lock                       the entry of the app's Rust module
#   crates/toolup-core/Cargo.toml      and its entries in Cargo.lock and
#   app/ext/toolup-native/Cargo.toml   app/ext/toolup-native/Cargo.lock
#
# Usage:
#
#   scripts/version.sh          prints the version, and fails when the places disagree
#   scripts/version.sh 0.1.0    sets 0.1.0 in every place and raises "build" by one
set -eu
cd "$(dirname "$0")/.."

# A file without carriage returns: a Windows checkout may end its lines with CRLF.
lf() { tr -d '\r' < "$1"; }

lock_version() {
  lf "$1" | awk -v name="name = \"$2\"" '$0 == name { getline; gsub(/^version = "|"$/, ""); print; exit }'
}

# One line per place: where, a tab, the version found there (empty when it is not found).
versions() {
  printf 'app/nsh.json\t%s\n' "$(lf app/nsh.json | sed -n 's/^  "version": "\(.*\)",$/\1/p')"
  printf 'app/nsh.json, toolup-native requirement\t%s\n' "$(lf app/nsh.json | awk '/"toolup-native": \{/ { found = 1 } found && /"version":/ { gsub(/[",]/, ""); print $2; exit }')"
  printf 'app/nsh.lock\t%s\n' "$(lf app/nsh.lock | awk '/"name": "toolup-native"/ { found = 1 } found && /"version":/ { gsub(/[",]/, ""); print $2; exit }')"
  for toml in crates/toolup-core/Cargo.toml app/ext/toolup-native/Cargo.toml; do
    # The first `version =` line is the [package] table's.
    printf '%s\t%s\n' "$toml" "$(lf "$toml" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -n 1)"
  done
  printf 'Cargo.lock, toolup-core\t%s\n' "$(lock_version Cargo.lock toolup-core)"
  printf 'app/ext/toolup-native/Cargo.lock, toolup-core\t%s\n' "$(lock_version app/ext/toolup-native/Cargo.lock toolup-core)"
  printf 'app/ext/toolup-native/Cargo.lock, toolup-native\t%s\n' "$(lock_version app/ext/toolup-native/Cargo.lock toolup-native)"
}

current() {
  list=$(versions)
  first=$(printf '%s\n' "$list" | head -n 1 | cut -f 2)
  if [ -z "$first" ] || printf '%s\n' "$list" | cut -f 2 | grep -qvxF "$first"; then
    echo "The places that hold the version disagree:" >&2
    printf '%s\n' "$list" >&2
    exit 1
  fi
  echo "$first"
}

if [ $# -eq 0 ]; then
  current
  exit 0
fi
if [ $# -ne 1 ] || ! printf '%s\n' "$1" | grep -Eqx '[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?'; then
  echo "usage: scripts/version.sh [<version>, such as 0.1.0 or 0.1.0-rc.1]" >&2
  exit 2
fi

OLD=$(current)
NEW=$1
OLD_BUILD=$(sed -n 's/^  "build": \([0-9][0-9]*\),$/\1/p' app/nsh.json)
[ -n "$OLD_BUILD" ] || { echo "app/nsh.json has no \"build\"" >&2; exit 1; }
BUILD=$((OLD_BUILD + 1))
export OLD NEW BUILD

perl -pi -e 's/^  "version": "\Q$ENV{OLD}\E",$/  "version": "$ENV{NEW}",/; s/^  "build": \d+,$/  "build": $ENV{BUILD},/' app/nsh.json
perl -0pi -e 's/("toolup-native": \{[^}]*"version": ")\Q$ENV{OLD}\E"/${1}$ENV{NEW}"/' app/nsh.json
perl -0pi -e 's/("name": "toolup-native",\s*"version": ")\Q$ENV{OLD}\E"/${1}$ENV{NEW}"/' app/nsh.lock
for toml in crates/toolup-core/Cargo.toml app/ext/toolup-native/Cargo.toml; do
  perl -pi -e '$done ||= s/^version = "\Q$ENV{OLD}\E"$/version = "$ENV{NEW}"/' "$toml"
done
perl -0pi -e 's/(\nname = "toolup-core"\nversion = ")\Q$ENV{OLD}\E"/${1}$ENV{NEW}"/' Cargo.lock app/ext/toolup-native/Cargo.lock
perl -0pi -e 's/(\nname = "toolup-native"\nversion = ")\Q$ENV{OLD}\E"/${1}$ENV{NEW}"/' app/ext/toolup-native/Cargo.lock

[ "$(current)" = "$NEW" ] || exit 1
# Cargo agrees with the lock files as they now are.
cargo metadata --locked --format-version 1 > /dev/null
cargo metadata --locked --format-version 1 --manifest-path app/ext/toolup-native/Cargo.toml > /dev/null
echo "Version $OLD -> $NEW, build $OLD_BUILD -> $BUILD"
