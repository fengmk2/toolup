#!/bin/sh
# Runs the packaged terminal app inside containers of other Linux distributions and prints one
# line per image: the image, its C library, and "ok" or the reason the app did not run.
#
# Each run goes through ../tui-app/ci-run.sh: a tmux session shows the app, presses its button
# from the keyboard and quits it with Ctrl+C.
#
#   sh distros.sh <package directory> <executable name> <image>...
#
# Exits with 1 when an image in EXPECT_OK (space separated) did not run the app.
set -u

dir=$(cd "$1" && pwd)
exe="$2"
shift 2
here=$(cd "$(dirname "$0")" && pwd)
status=0

for image in "$@"; do
    if ! docker pull -q "$image" >/dev/null 2>&1; then
        echo "$image | could not pull"
        continue
    fi
    libc=$(docker run --rm "$image" sh -c 'ldd --version 2>&1 | head -1')
    name="toolup-distro-$$"
    # ci-run.sh takes one program to start: this one starts the app in the container, with the
    # tmux pane as its terminal.
    wrapper=$(mktemp)
    cat > "$wrapper" <<WRAPPER
#!/bin/sh
exec docker run --rm -it --name $name -v "$dir:/app:ro" $image "/app/$exe"
WRAPPER
    chmod +x "$wrapper"
    if out=$(sh "$here/../tui-app/ci-run.sh" "$wrapper" 2>&1); then
        result="ok"
    else
        # The loader's complaint, else whatever the failed step printed.
        result=$(printf '%s\n' "$out" | grep -m1 -E 'not found|No such file|cannot|error' || printf '%s\n' "$out" | grep -m1 FAILED)
        result=$(printf '%s' "$result" | cut -c1-150)
        case " ${EXPECT_OK:-} " in *" $image "*) status=1 ;; esac
    fi
    docker rm -f "$name" >/dev/null 2>&1
    rm -f "$wrapper"
    echo "$image | $libc | $result"
done
exit $status
