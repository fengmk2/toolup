#!/bin/sh
# Writes src/bindings.rs: Rust bindings for WinGet's COM interface, from its metadata file.
#
#   sh gen.sh                           # writes src/bindings.rs
#   OUT=/tmp/bindings.rs sh gen.sh      # writes somewhere else
set -eu

here=$(cd "$(dirname "$0")" && pwd)
out="${OUT:-$here/src/bindings.rs}"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

sh "$here/fetch-winmd.sh" "$work"
cargo run --quiet --manifest-path "$here/gen/Cargo.toml" -- \
  "$work/Microsoft.Management.Deployment.winmd" "$out"
