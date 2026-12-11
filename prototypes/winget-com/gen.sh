#!/bin/sh
# Writes the Rust bindings for WinGet's COM interface from its metadata file. The core keeps them,
# beside the metadata file it ships, and this prototype uses the same file.
#
#   sh gen.sh                           # writes crates/toolup-core/src/winget/bindings.rs
#   OUT=/tmp/bindings.rs sh gen.sh      # writes somewhere else
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out="${OUT:-$here/../../crates/toolup-core/src/winget/bindings.rs}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

sh "$here/fetch-winmd.sh" "$work"
cargo run --quiet --manifest-path "$here/gen/Cargo.toml" -- \
  "$work/Microsoft.Management.Deployment.winmd" "$out"
