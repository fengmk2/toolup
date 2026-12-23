"""Toolup in a terminal on Linux or macOS: tmux is the terminal."""

import shlex
import subprocess
import time

from control import Failure, Screen

COLUMNS, LINES = 140, 45


class Tmux(Screen):
    def __init__(self, exe, logs):
        self.status = logs / "exit-code"
        self.status.unlink(missing_ok=True)
        # The shell keeps the exit code and the terminal. tmux 3.4 can miss that a program ended.
        shell = f"{shlex.quote(str(exe))}; echo $? > {shlex.quote(str(self.status))}; sleep 600"
        self.tmux("new-session", "-d", "-s", "app", "-x", str(COLUMNS), "-y", str(LINES), shell)

    def tmux(self, *args):
        done = subprocess.run(["tmux", "-L", "toolup-tasks", *args], capture_output=True, text=True)
        if done.returncode != 0:
            raise Failure(f"tmux {args[0]}: {done.stderr.strip()}")
        return done.stdout

    def lines(self):
        return [line.rstrip() for line in self.tmux("capture-pane", "-p", "-t", "app").splitlines()]

    def click(self, x, y):
        # The mouse as xterm reports it (SGR), pressed and released.
        for end in "Mm":
            self.tmux("send-keys", "-t", "app", "-l", f"\x1b[<0;{x + 1};{y + 1}{end}")
            time.sleep(0.05)

    def type(self, text):
        self.tmux("send-keys", "-t", "app", "-l", text)

    def keys(self, *names):
        for name in names:
            self.tmux("send-keys", "-t", "app", name)
            time.sleep(0.05)

    def alive(self):
        return not (self.status.exists() and self.status.read_text().strip())

    def code(self):
        return int(self.status.read_text())

    def stop(self):
        self.tmux("kill-server")

    def picture(self, path):
        path.with_suffix(".txt").write_text("\n".join(self.lines()), encoding="utf-8")
