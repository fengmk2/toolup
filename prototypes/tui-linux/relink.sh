#!/bin/sh
# Packages the terminal app again, with its executable linked against an older glibc.
#
# `nsh package` builds for the machine it runs on, and the nsh tool itself asks for glibc 2.39,
# so the build cannot move into an older distribution. This script leaves the build where it is
# and swaps the linker: zig links against the glibc version given, whatever the machine has.
#
# Run it in the app's directory after one `nsh package`, with cargo-zigbuild and zig installed.
#
#   sh relink.sh <glibc version> <output directory>
set -eu

version="$1"
out="$2"
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *) echo "unknown processor: $(uname -m)" >&2; exit 2 ;;
esac

wrapper="${TMPDIR:-/tmp}/zig-link-glibc-$version.sh"
cat > "$wrapper" <<WRAPPER
#!/bin/sh
exec cargo-zigbuild zig cc -- -target $arch-linux-gnu.$version "\$@"
WRAPPER
chmod +x "$wrapper"

# Cargo does not track the linker, so it links again only when the executable is gone.
find target .nsh -type f \( -name 'nsh-app-*-tui-host' -o -name 'nsh_app_*_tui_host-*' \) -print -delete 2>/dev/null || true

# Cargo reads the linker for a target from CARGO_TARGET_<TRIPLE>_LINKER.
variable="CARGO_TARGET_$(printf '%s' "$arch" | tr 'a-z' 'A-Z')_UNKNOWN_LINUX_GNU_LINKER"
env "$variable=$wrapper" nsh package . --target tui -o "$out" -v
