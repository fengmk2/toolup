#!/bin/sh
# Builds the terminal app's executable for musl and puts it into a copy of the package, which then
# runs on any Linux of its processor, Alpine included: musl links into the executable.
#
# `nsh package` builds for the machine it runs on and has no option for another C library. This
# script runs the cargo build NSH runs for the terminal host, on the workspace NSH wrote, through
# cargo-zigbuild with a musl target. The rest of the package (nsh/app.json, nsh/bundle.nshc and
# the assets) is the one `nsh package` made. From prototypes/tui-linux/musl.sh, which ran the
# prototype app on Alpine (prototypes/README.md, section 2).
#
# Run it in the app's directory after `nsh package . --target tui -o <directory>`, with zig,
# cargo-zigbuild and the Rust musl target installed.
#
#   sh musl.sh <package directory> <executable name> <output directory>
set -eu

package="$1"
exe="$2"
out="$3"
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64 | arm64) arch=aarch64 ;;
    *)
        echo "unknown processor: $(uname -m)" >&2
        exit 2
        ;;
esac
triple="$arch-unknown-linux-musl"

# `nsh package` writes the host's workspace under .nsh/rust-describe; `nsh run` and `nsh test`
# write theirs under .nsh/rust.
workspace=""
for candidate in .nsh/rust-describe/tui .nsh/rust/tui; do
    if [ -f "$candidate/Cargo.toml" ]; then
        workspace="$candidate"
        break
    fi
done
if [ -z "$workspace" ]; then
    echo "no terminal host workspace under .nsh: run nsh package first" >&2
    exit 2
fi
name=$(sed -n 's/^name = "\(.*\)"$/\1/p' "$workspace/tui-host/Cargo.toml" | head -1)
echo "host $name in $workspace, for $triple"

# NSH's own build of the host is
#   cargo build --manifest-path <workspace>/Cargo.toml -p <host> --release
# with ./target as the target directory.
CARGO_TARGET_DIR="$PWD/target" cargo zigbuild --manifest-path "$workspace/Cargo.toml" -p "$name" --release --target "$triple"

mkdir -p "$out"
copy="$out/$(basename "$package")"
rm -rf "$copy"
cp -R "$package" "$copy"
cp "target/$triple/release/$name" "$copy/$exe"
