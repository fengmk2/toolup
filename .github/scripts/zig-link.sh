#!/bin/sh
# The linker cargo calls in place of the system's when Package the terminal app builds on Linux:
# zig, aimed at the glibc version in TOOLUP_GLIBC (2.17), whatever glibc the runner has. The
# prototype that found this is prototypes/tui-linux/zig-link.sh (see prototypes/README.md).
#
# Cargo builds a crate again when the linker's path changes, so the version comes from the
# environment and this path stays the same.
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) echo "zig-link.sh: unknown processor $(uname -m)" >&2; exit 2 ;;
esac
exec cargo-zigbuild zig cc -- -target "$arch-linux-gnu.${TOOLUP_GLIBC:?set it to a glibc version}" "$@"
