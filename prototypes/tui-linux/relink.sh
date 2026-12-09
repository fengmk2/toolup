#!/bin/sh
# Packages the terminal app with its executable linked against an older glibc.
#
# `nsh package` builds for the machine it runs on, and the nsh tool itself asks for glibc 2.39,
# so the build cannot move into an older distribution. This script leaves the build where it is
# and swaps the linker for zig-link.sh.
#
# The first run builds every crate (cargo builds again when the linker changes). Later runs
# build the host's own small crate and link.
#
# Run it in the app's directory, with cargo-zigbuild and zig installed.
#
#   sh relink.sh <glibc version> <output directory>
set -eu

version="$1"
out="$2"
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname -m)" in
    x86_64) arch=X86_64 ;;
    aarch64 | arm64) arch=AARCH64 ;;
    *) echo "unknown processor: $(uname -m)" >&2; exit 2 ;;
esac

# Cargo does not know the glibc version changed. A newer main.rs makes it build the host's own
# crate again, and so link again. NSH writes main.rs only when its contents change.
for main in .nsh/rust-describe/tui/tui-host/main.rs .nsh/rust/tui/tui-host/main.rs; do
    [ -f "$main" ] && touch "$main"
done

# Cargo reads the linker for a target from CARGO_TARGET_<TRIPLE>_LINKER.
env "CARGO_TARGET_${arch}_UNKNOWN_LINUX_GNU_LINKER=$here/zig-link.sh" "TOOLUP_GLIBC=$version" \
    nsh package . --target tui -o "$out" -v
