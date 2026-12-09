#!/bin/sh
# Packages the terminal app with its executable linked against an older glibc.
#
# `nsh package` builds for the machine it runs on, and the nsh tool itself asks for glibc 2.39,
# so the build cannot move into an older distribution. This script leaves the build where it is
# and swaps the linker for zig-link.sh.
#
# The first run builds every crate (cargo builds again when the linker changes). Later runs for
# another glibc version only link.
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

# Cargo does not know the glibc version changed: it links again only when the executable is gone.
find target .nsh -type f \( -name 'nsh-app-*-tui-host' -o -name 'nsh_app_*_tui_host-*' \) -delete 2>/dev/null || true

# Cargo reads the linker for a target from CARGO_TARGET_<TRIPLE>_LINKER.
env "CARGO_TARGET_${arch}_UNKNOWN_LINUX_GNU_LINKER=$here/zig-link.sh" "TOOLUP_GLIBC=$version" \
    nsh package . --target tui -o "$out" -v
