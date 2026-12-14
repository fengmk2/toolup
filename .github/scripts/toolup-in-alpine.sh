#!/bin/sh
# Starts the terminal app of a package directory in an Alpine container, on this terminal, for
# tui-first-screen.rb: SIGTERM to this script reaches the app, which docker does not pass on to a
# container with a terminal of its own. Exits with the app's status.
#
#   TOOLUP_DIR=<package directory> [ALPINE=alpine:3.21] sh toolup-in-alpine.sh
#
# The package directory is /app in the container, and the app /app/toolup.
set -u

name="toolup-alpine-$$"
trap 'docker kill --signal TERM "$name" > /dev/null 2>&1' TERM
# A command in the background of a script reads /dev/null: the app reads the terminal.
docker run --rm -i -t --name "$name" -e TERM -v "$TOOLUP_DIR:/app:ro" "${ALPINE:-alpine:3.21}" /app/toolup < /dev/tty &
child=$!
wait "$child"
status=$?
# The trap ended the first wait: wait for the app to quit.
if [ "$status" -gt 128 ]; then
    wait "$child"
    status=$?
fi
exit "$status"
