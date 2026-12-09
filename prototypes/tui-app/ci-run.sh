#!/bin/sh
# Starts the packaged terminal app in a tmux session of its own, presses its button from the
# keyboard and quits it with Ctrl+C. Prints the screens it saw; fails when a step does not
# show what it should.
#
#   sh ci-run.sh ".nsh/out/Toolup Proto/toolupproto"
set -u

exe="$1"
socket="toolup-proto-$$"

t() { tmux -L "$socket" "$@"; }
screen() { t capture-pane -p -t main | sed -e 's/[[:space:]]*$//' | awk 'NF {last = NR} {line[NR] = $0} END {for (i = 1; i <= last; i++) print line[i]}'; }
wait_for() {
    tries=0
    until t capture-pane -p -t main 2>/dev/null | grep -q -E "$1"; do
        tries=$((tries + 1))
        [ "$tries" -gt 100 ] && return 1
        sleep 0.2
    done
}
fail() {
    echo "FAILED: $1"
    screen
    t kill-server 2>/dev/null
    exit 1
}

t new-session -d -s main -x 110 -y 24 "'$exe'; echo EXIT=\$?; cat"
wait_for 'Press me|EXIT=' || fail "no first frame"
echo "=== first frame"
screen
t capture-pane -p -t main | grep -q 'EXIT=' && fail "the app exited at once"

# Tab enters the table, Escape leaves it, Tab reaches the button, Enter presses it.
t send-keys -t main Tab; sleep 0.3
t send-keys -t main Escape; sleep 0.3
t send-keys -t main Tab; sleep 0.3
t send-keys -t main Enter
wait_for 'Pressed once' || fail "the keyboard did not press the button"
echo "=== after the keyboard press"
screen | tail -1

t send-keys -t main C-c
wait_for 'EXIT=' || fail "Ctrl+C did not quit the app"
t capture-pane -p -t main | grep -E 'EXIT=' | head -1
t capture-pane -p -t main | grep -q 'EXIT=0' || fail "the app did not exit with 0"
t kill-server 2>/dev/null
echo "ok"
