#!/bin/sh
# Installs Toolup's terminal app for the current user, on macOS and Linux:
#
#   curl -fsSL https://github.com/fengmk2/toolup/releases/latest/download/install.sh | sh
#
# It downloads the package for this system from a release, checks it against the release's
# SHA256SUMS, unpacks it into ~/.local/share/toolup/self and links ~/.local/bin/toolup to it. On
# a Linux with musl (Alpine) it takes the static build. Running it again installs the latest
# version over the one in place: the terminal app does not update itself.
#
#   --app                 also install the desktop app: into ~/Applications on macOS, into
#                         ~/.local/share/toolup/app with a menu entry on Linux
#   TOOLUP_VERSION=0.6.0  install that version, not the latest
#   TOOLUP_RELEASE_URL    the address of a directory with a release's files, in place of GitHub's,
#                         or the path of one on this machine
#
# It needs no administrator rights and changes no shell profile: when ~/.local/bin is not on
# PATH, it prints the line to add.
set -eu

repo=fengmk2/toolup

say() {
    printf '%s\n' "$*"
}

fail() {
    printf 'toolup install: %s\n' "$*" >&2
    exit 1
}

app=no
for arg in "$@"; do
    case "$arg" in
        --app) app=yes ;;
        -h | --help)
            say "Installs Toolup's terminal app into ~/.local/share/toolup/self and links ~/.local/bin/toolup."
            say "  --app                 also install the desktop app"
            say "  TOOLUP_VERSION=0.6.0  install that version, not the latest"
            say "  TOOLUP_RELEASE_URL    the address of a directory with a release's files"
            exit 0
            ;;
        *) fail "unknown option $arg" ;;
    esac
done

case "$(uname -s)" in
    Darwin) system=macos ;;
    Linux) system=linux ;;
    *) fail "this script installs on macOS and Linux. On Windows, run in PowerShell: irm https://github.com/$repo/releases/latest/download/install.ps1 | iex" ;;
esac

case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) fail "Toolup has no build for the processor $(uname -m)" ;;
esac
# A shell that Rosetta translates says x86_64 on Apple silicon.
if [ "$system" = macos ] && [ "$(sysctl -n sysctl.proc_translated 2> /dev/null || echo 0)" = 1 ]; then
    arch=aarch64
fi

package=toolup-tui
if [ "$system" = linux ] && ls /lib/ld-musl-* > /dev/null 2>&1; then
    package=toolup-tui-musl
fi

if [ -n "${TOOLUP_RELEASE_URL:-}" ]; then
    base=${TOOLUP_RELEASE_URL%/}
elif [ -n "${TOOLUP_VERSION:-}" ]; then
    base="https://github.com/$repo/releases/download/v${TOOLUP_VERSION#v}"
else
    base="https://github.com/$repo/releases/latest/download"
fi

# Downloads $1 into the file $2. A directory on this machine works too, for a release's files
# before they are published.
download() {
    if [ -d "${1%/*}" ]; then
        cp "$1" "$2"
    elif command -v curl > /dev/null 2>&1; then
        curl -fsSL --retry 3 -o "$2" "$1"
    elif command -v wget > /dev/null 2>&1; then
        wget -q -O "$2" "$1"
    else
        fail "this script needs curl or wget"
    fi
}

sha256() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif command -v shasum > /dev/null 2>&1; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    else
        fail "this script needs sha256sum or shasum to check the download"
    fi
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' INT TERM

if ! download "$base/SHA256SUMS" "$tmp/SHA256SUMS"; then
    fail "could not download $base/SHA256SUMS"
fi

# The file whose name matches the extended regular expression $1, from SHA256SUMS: prints its
# name and its SHA-256. A version starts with a digit, so `toolup-tui-[0-9]` leaves out the
# musl build.
pick() {
    awk -v pattern="$1" '{ name = $2; sub(/^\*/, "", name) } name ~ pattern { print name, $1; exit }' "$tmp/SHA256SUMS"
}

# Downloads the file named $1 with the SHA-256 $2 and checks it.
fetch() {
    if ! download "$base/$1" "$tmp/$1"; then
        fail "could not download $base/$1"
    fi
    actual=$(sha256 "$tmp/$1")
    if [ "$actual" != "$2" ]; then
        fail "the SHA-256 of $1 is $actual, but SHA256SUMS says $2. Nothing was installed."
    fi
}

found=$(pick "^$package-[0-9][^ ]*-$system-$arch\\.tar\\.gz\$")
if [ -z "$found" ]; then
    if [ "$package" = toolup-tui-musl ]; then
        fail "this release has no build for musl, which this Linux uses. Toolup 0.6.0 and later have one."
    fi
    fail "this release has no terminal app for $system $arch"
fi
name=${found% *}
version=${name#"$package"-}
version=${version%-"$system-$arch".tar.gz}
say "Installing Toolup $version for $system $arch"
fetch "$name" "${found#* }"

data="$HOME/.local/share/toolup"
self="$data/self"
bin="$HOME/.local/bin"
link="$bin/toolup"

# A file of another install stays: the script replaces only its own link.
if [ -e "$link" ] || [ -L "$link" ]; then
    case "$(readlink "$link" 2> /dev/null || true)" in
        "$self/toolup") ;;
        *) fail "$link exists and is not the link this script makes. Remove it, then run the script again." ;;
    esac
fi

mkdir -p "$data" "$bin"
rm -rf "$data/.self.new"
mkdir "$data/.self.new"
tar -xzf "$tmp/$name" -C "$data/.self.new"
if [ ! -x "$data/.self.new/Toolup/toolup" ]; then
    rm -rf "$data/.self.new"
    fail "$name has no Toolup/toolup. Nothing was installed."
fi
rm -rf "$self"
mv "$data/.self.new/Toolup" "$self"
rmdir "$data/.self.new"
ln -sf "$self/toolup" "$link"
say "Put the terminal app in $self and linked $link to it."

if [ "$app" = yes ]; then
    if [ "$system" = macos ]; then
        found=$(pick "^Toolup-[0-9][^ ]*-macos-universal\\.zip\$")
        [ -n "$found" ] || fail "this release has no desktop app for macOS"
        fetch "${found% *}" "${found#* }"
        mkdir "$tmp/app"
        ditto -x -k "$tmp/${found% *}" "$tmp/app"
        [ -d "$tmp/app/Toolup.app" ] || fail "${found% *} has no Toolup.app"
        mkdir -p "$HOME/Applications"
        rm -rf "$HOME/Applications/Toolup.app"
        mv "$tmp/app/Toolup.app" "$HOME/Applications/Toolup.app"
        say "Put the desktop app in $HOME/Applications/Toolup.app."
        if [ -d /Applications/Toolup.app ]; then
            say "/Applications/Toolup.app is another copy, which this script leaves alone."
        fi
    else
        [ "$package" = toolup-tui ] || fail "the desktop app needs glibc and GTK 4, and this Linux uses musl"
        found=$(pick "^Toolup-[0-9][^ ]*-linux-$arch\\.tar\\.gz\$")
        [ -n "$found" ] || fail "this release has no desktop app for Linux $arch"
        fetch "${found% *}" "${found#* }"
        rm -rf "$data/.app.new"
        mkdir "$data/.app.new"
        tar -xzf "$tmp/${found% *}" -C "$data/.app.new"
        [ -x "$data/.app.new/Toolup/Toolup" ] || fail "${found% *} has no Toolup/Toolup"
        rm -rf "$data/app"
        mv "$data/.app.new/Toolup" "$data/app"
        rmdir "$data/.app.new"
        # The package's entry runs `Toolup` from PATH: this one names the files it installed.
        entries="$HOME/.local/share/applications"
        mkdir -p "$entries"
        for desktop in "$data/app"/*.desktop; do
            sed -e "s|^Exec=.*|Exec=\"$data/app/Toolup\"|" \
                -e "s|^Icon=\\(.*\\)|Icon=$data/app/\\1.png|" \
                "$desktop" > "$entries/$(basename "$desktop")"
        done
        if command -v update-desktop-database > /dev/null 2>&1; then
            update-desktop-database "$entries" > /dev/null 2>&1 || true
        fi
        say "Put the desktop app in $data/app and its menu entry in $entries."
    fi
fi

case ":$PATH:" in
    *":$bin:"*)
        on_path=$(command -v toolup 2> /dev/null || true)
        if [ -n "$on_path" ] && [ "$on_path" != "$link" ]; then
            say "PATH finds another toolup first: $on_path"
        fi
        say "Run toolup to start it."
        ;;
    *)
        say ""
        say "$bin is not on PATH. Add it in your shell's profile:"
        # `docker run` sets no SHELL.
        login_shell=${SHELL:-}
        case "${login_shell##*/}" in
            fish) say "  fish_add_path $bin" ;;
            zsh) say "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.zshrc" ;;
            bash)
                if [ "$system" = macos ]; then
                    say "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.bash_profile"
                else
                    say "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.bashrc"
                fi
                ;;
            *) say "  export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
        esac
        say "Then open a new terminal and run toolup, or run $link now."
        ;;
esac
