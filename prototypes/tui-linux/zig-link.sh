#!/bin/sh
# The linker cargo calls in place of the system's: zig, aimed at the glibc version in
# TOOLUP_GLIBC (for example 2.28), whatever glibc the machine has.
#
# Cargo counts the linker's path among the things that make it build a crate again. So the
# version comes from the environment, and this path stays the same for every version.
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) echo "zig-link.sh: unknown processor $(uname -m)" >&2; exit 2 ;;
esac
exec cargo-zigbuild zig cc -- -target "$arch-linux-gnu.${TOOLUP_GLIBC:?set it to a glibc version}" "$@"
