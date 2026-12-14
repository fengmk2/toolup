#!/bin/sh
# Tests install.sh against stand-in releases in a temporary directory, with a home directory of
# its own: the terminal app is a shell script that prints its version. It runs on macOS, on Linux
# and in an Alpine container, where install.sh takes the musl build.
#
#   sh scripts/install-test.sh

# `check` evaluates its second argument, so the quotes keep it for later.
# shellcheck disable=SC2016
set -eu

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$(uname -s)" in
    Darwin) system=macos ;;
    *) system=linux ;;
esac
case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    *) arch=aarch64 ;;
esac
if [ "$system" = macos ] && [ "$(sysctl -n sysctl.proc_translated 2> /dev/null || echo 0)" = 1 ]; then
    arch=aarch64
fi
musl=no
if [ "$system" = linux ] && ls /lib/ld-musl-* > /dev/null 2>&1; then
    musl=yes
fi

failed=0
check() {
    if eval "$2"; then
        echo "ok: $1"
    else
        echo "FAILED: $1"
        failed=1
    fi
}

sha256() {
    if command -v sha256sum > /dev/null 2>&1; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# A release of version $1 in $work/release-$1, with the packages a release has for this system.
release() {
    dir="$work/release-$1"
    mkdir -p "$dir/build/Toolup/nsh"
    printf '#!/bin/sh\necho "toolup %s"\n' "$1" > "$dir/build/Toolup/toolup"
    chmod +x "$dir/build/Toolup/toolup"
    echo '{}' > "$dir/build/Toolup/nsh/app.json"
    for package in toolup-tui toolup-tui-musl; do
        tar -czf "$dir/$package-$1-$system-$arch.tar.gz" -C "$dir/build" Toolup
    done
    # The desktop app.
    mkdir -p "$dir/app/Toolup.app/Contents/MacOS" "$dir/linux/Toolup"
    printf '#!/bin/sh\n' > "$dir/app/Toolup.app/Contents/MacOS/Toolup"
    printf '#!/bin/sh\n' > "$dir/linux/Toolup/Toolup"
    chmod +x "$dir/app/Toolup.app/Contents/MacOS/Toolup" "$dir/linux/Toolup/Toolup"
    printf '[Desktop Entry]\nType=Application\nName=Toolup\nExec=Toolup\nIcon=com.fengmk2.toolup\n' \
        > "$dir/linux/Toolup/com.fengmk2.toolup.desktop"
    : > "$dir/linux/Toolup/com.fengmk2.toolup.png"
    tar -czf "$dir/Toolup-$1-linux-$arch.tar.gz" -C "$dir/linux" Toolup
    if [ "$system" = macos ]; then
        ditto -c -k --keepParent "$dir/app/Toolup.app" "$dir/Toolup-$1-macos-universal.zip"
    fi
    (cd "$dir" && for file in *.tar.gz *.zip; do
        if [ -e "$file" ]; then printf '%s  %s\n' "$(sha256 "$file")" "$file"; fi
    done > SHA256SUMS)
}

home="$work/home"
mkdir -p "$home"
# A clean environment, as a new user has: no ~/.local/bin on PATH. `login_shell` empty leaves
# SHELL out, as `docker run` does.
login_shell=/bin/zsh
install() {
    env -i HOME="$home" PATH=/usr/bin:/bin:/usr/sbin:/sbin ${login_shell:+SHELL="$login_shell"} \
        TOOLUP_RELEASE_URL="$work/release-$1" sh "$here/install.sh" ${2:+"$2"} > "$work/out" 2>&1
}

release 1.0.0
release 1.1.0
release 1.2.0

check "installs the terminal app" "install 1.0.0"
check "links ~/.local/bin/toolup" '[ "$("$home/.local/bin/toolup")" = "toolup 1.0.0" ]'
check "says the bin directory is not on PATH" "grep -q 'is not on PATH' '$work/out'"
check "names the line for zsh" "grep -q '>> ~/.zshrc' '$work/out'"
check "keeps the package's other files" "[ -f '$home/.local/share/toolup/self/nsh/app.json' ]"
if [ "$musl" = yes ]; then
    check "takes the musl build" "grep -q 'Installing Toolup 1.0.0 for linux' '$work/out'"
fi

check "installs a newer version over the old one" "install 1.1.0"
check "and the link runs it" '[ "$("$home/.local/bin/toolup")" = "toolup 1.1.0" ]'

login_shell=
check "installs without SHELL, as in a container" "install 1.1.0"
check "and finishes" "grep -q 'Then open a new terminal' '$work/out'"
login_shell=/bin/zsh

# A package that does not match its sum installs nothing.
package=toolup-tui
[ "$musl" = no ] || package=toolup-tui-musl
echo changed >> "$work/release-1.2.0/$package-1.2.0-$system-$arch.tar.gz"
check "refuses a package whose sum differs" "! install 1.2.0"
check "and says so" "grep -q 'Nothing was installed' '$work/out'"
check "and keeps the installed version" '[ "$("$home/.local/bin/toolup")" = "toolup 1.1.0" ]'

# A release without the musl build, as before 0.6.0.
mkdir "$work/release-old"
grep -v musl "$work/release-1.1.0/SHA256SUMS" > "$work/release-old/SHA256SUMS"
cp "$work/release-1.1.0"/*.tar.gz "$work/release-old/"
if [ "$musl" = yes ]; then
    check "says when a release has no musl build" "! install old && grep -q 'no build for musl' '$work/out'"
else
    check "takes the glibc build, not the musl one" "install old"
fi

# Another install's toolup stays.
rm "$home/.local/bin/toolup"
echo 'another' > "$home/.local/bin/toolup"
check "leaves a toolup it did not put there" "! install 1.1.0 && grep -q 'is not the link this script makes' '$work/out'"
check "and does not touch it" "[ \"\$(cat '$home/.local/bin/toolup')\" = another ]"
rm "$home/.local/bin/toolup"

if [ "$musl" = no ]; then
    check "installs the desktop app with --app" "install 1.1.0 --app"
    if [ "$system" = macos ]; then
        check "into ~/Applications" "[ -x '$home/Applications/Toolup.app/Contents/MacOS/Toolup' ]"
    else
        entry="$home/.local/share/applications/com.fengmk2.toolup.desktop"
        check "into ~/.local/share/toolup/app" "[ -x '$home/.local/share/toolup/app/Toolup' ]"
        check "with a menu entry that names it" "grep -qx 'Exec=\"$home/.local/share/toolup/app/Toolup\"' '$entry'"
        check "and its icon" "grep -qx 'Icon=$home/.local/share/toolup/app/com.fengmk2.toolup.png' '$entry'"
    fi
else
    check "refuses the desktop app on musl" "! install 1.1.0 --app && grep -q 'uses musl' '$work/out'"
fi

if [ "$failed" = 1 ]; then
    echo "--- the last run said:"
    cat "$work/out"
    exit 1
fi
