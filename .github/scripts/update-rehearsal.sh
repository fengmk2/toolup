#!/usr/bin/env bash
# One update of the rehearsal on macOS or Linux (update-rehearsal.yml). Installs Toolup $FROM
# from the release file $1, lets it update itself, and checks that $TO is on disk and starts.
#
# The app's data directory keeps NSH's update prompt choices (`updates/prompt.json`). With
# "Automatically download and install updates" chosen, the check at start downloads the update
# without asking and installs it as the app quits. The app logs both steps at info level.
set -euo pipefail

file=$1
apps="$RUNNER_TEMP/apps"
logs="$RUNNER_TEMP/rehearsal-logs"
mkdir -p "$apps" "$logs"

case "$RUNNER_OS" in
  macOS)
    ditto -x -k "$file" "$apps"
    root="$apps/Toolup.app"
    exe="$root/Contents/MacOS/Toolup"
    config="$root/Contents/Resources/nsh/assets/nsh-updater.json"
    data="$HOME/Library/Application Support/com.fengmk2.toolup"
    # NSH quits on a Quit request (the menu item, an Apple event), not on SIGTERM.
    swiftc -O .github/scripts/macos-quit.swift -o "$RUNNER_TEMP/quit"
    quit() { "$RUNNER_TEMP/quit" "$1"; }
    ;;
  Linux)
    tar -xzf "$file" -C "$apps"
    root="$apps/Toolup"
    exe="$root/Toolup"
    config="$root/nsh/assets/nsh-updater.json"
    data="${XDG_DATA_HOME:-$HOME/.local/share}/com.fengmk2.toolup"
    # NSH quits on the first SIGTERM as its Quit item does.
    quit() { kill -TERM "$1"; }
    ;;
  *)
    echo "::error::No rehearsal for $RUNNER_OS here" >&2
    exit 1
    ;;
esac
log="$data/logs/app.log"
trap 'cp "$log" "$logs/app.log" 2>/dev/null || true' EXIT

version() { python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["version"])' "$config"; }
# Waits up to $2 seconds for process $1 to end; fails when it is still there.
ended() {
  for _ in $(seq "$2"); do
    kill -0 "$1" 2>/dev/null || return 0
    sleep 1
  done
  ! kill -0 "$1" 2>/dev/null
}

installed=$(version)
echo "Installed $installed at $root"
if [ "$installed" != "$FROM" ]; then
  echo "::error::The package holds version $installed, not $FROM"
  exit 1
fi

mkdir -p "$data/updates"
printf '{"automatic":true}\n' > "$data/updates/prompt.json"

"$exe" > "$logs/first.log" 2>&1 &
pid=$!
staged=
for _ in $(seq 180); do
  sleep 1
  if ! kill -0 "$pid" 2>/dev/null; then
    echo "::error::The app exited on its own"
    break
  fi
  if grep -qsF "version $TO installs as the app quits" "$log"; then
    staged=1
    break
  fi
  if grep -qsE "updater: check:|cannot install version" "$log"; then
    break
  fi
done
grep -sF "updater" "$log" || true
if [ -z "$staged" ]; then
  echo "::error::$FROM did not download $TO to install as it quits"
  kill "$pid" 2>/dev/null || true
  exit 1
fi

quit "$pid"
if ! ended "$pid" 60; then
  echo "::error::The app did not quit within a minute"
  kill -9 "$pid"
  exit 1
fi
if ! grep -sF "installed version $TO as the app quit" "$log"; then
  echo "::error::The app quit without installing $TO"
  exit 1
fi
now=$(version)
echo "On disk after the quit: $now"
if [ "$now" != "$TO" ]; then
  echo "::error::The app on disk is $now, not $TO"
  exit 1
fi
if [ "$RUNNER_OS" = macOS ]; then
  codesign --verify --deep --strict "$root"
  echo "codesign accepts the updated app"
fi

# The new version starts, runs its own check and quits.
"$exe" > "$logs/second.log" 2>&1 &
pid=$!
sleep 20
if ! kill -0 "$pid" 2>/dev/null; then
  echo "::error::$TO exited on its own after the update"
  exit 1
fi
quit "$pid"
if ! ended "$pid" 60; then
  echo "::error::$TO did not quit within a minute"
  kill -9 "$pid"
  exit 1
fi
echo "$FROM updated itself to $TO, which starts"
