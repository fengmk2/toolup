"""Installs, updates and uninstalls tools for real in a packaged Toolup, by pressing what a user
presses, and checks on disk what came of it. In the window it presses through the platform's
accessibility API, in a terminal with the mouse and the keyboard.

    python3 run.py window|terminal <Toolup's executable> <directory for logs>

It installs the npm package semver 7.6.0 itself, gives Toolup a list with bat and the npm package
json5, and then in the app:

1. installs bat from its page: a release's archive on Linux, WinGet on Windows
2. installs json5, the entry the list still misses
3. updates semver, a package outside the catalog, and uninstalls it
4. uninstalls json5 and bat, and finds both missing again

It changes the machine it runs on, so it runs on GitHub's runners and in a container alone:
TOOLUP_TEST_MACHINE=1 says that this machine is one to throw away.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

from control import Control, Failure

WINDOWS = os.name == "nt"
OLD_SEMVER = "7.6.0"
LIST = 'format = 1\nname = "Test"\ntools = ["bat"]\n\n[packages]\nnpm = ["json5"]\n'

# The end of a terminal's line, inside the frame of a card or a dialog.
EDGE = r"(?=\s*│)"
NOT_INSTALLED = Control("view-available", "Not installed", r"Not installed \d")
OUTSIDE = Control("view-outside", "Outside the catalog", r"Outside the catalog \d")
OWN_LIST = Control("view-list", "List", r"List, \d+ missing")
INSTALLED = Control("view-all", "Installed", r"(?<![\w ] )\bInstalled \d")
INSTALL = Control("install", "Install", "Install" + EDGE)
INSTALL_MISSING = Control("install-missing", "Install 1 missing", "Install 1 missing")
UPDATE = Control("update-0", "Update to", r"Update to \d")
MORE = Control("more-0", "More actions", "⋯")
UNINSTALL = Control("uninstall-0", "Uninstall", r"\bUninstall\b(?!:| \w)")
RUN = Control("confirm-run", "Run", r"\bRun" + EDGE)


def output(*command):
    """What a command prints. On Windows it gets no console window, which would cover the app's."""
    flags = subprocess.CREATE_NO_WINDOW if WINDOWS else 0
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", creationflags=flags)
    return done.stdout


def npm(*args):
    # npm is a script on Windows, npm.cmd, which needs its whole path.
    return output(shutil.which("npm"), *args)


def package(name):
    """The version of npm's global package `name`, or None."""
    held = json.loads(npm("ls", "--global", "--depth=0", "--json")).get("dependencies", {})
    return held.get(name, {}).get("version")


def bat():
    """bat's executable where the catalog's recipe for this system puts it, or None."""
    if not WINDOWS:
        path = Path.home() / ".local/bin/bat"
        return path if path.exists() else None
    winget = Path(os.environ["LOCALAPPDATA"]) / "Microsoft/WinGet"
    return next((winget / "Packages").glob("sharkdp.bat_*/**/bat.exe"), None)


def expect(what, truth):
    if not truth:
        raise Failure(f"expected {what}")
    print(f"  on disk: {what}")


def prepare():
    if bat() or package("json5"):
        raise Failure("bat or json5 is on this machine already")
    print(npm("install", "--global", f"semver@{OLD_SEMVER}").strip())
    expect(f"semver {OLD_SEMVER}", package("semver") == OLD_SEMVER)
    home = Path.home()
    data = Path(os.environ["LOCALAPPDATA"]) / "toolup" if WINDOWS else home / ".local/share/toolup"
    data.mkdir(parents=True, exist_ok=True)
    (home / "toolup-list.toml").write_text(LIST, encoding="utf-8")
    # The controls are found by their English texts. The catalog is the one built into the package.
    settings = {"language": "en", "catalog": {"auto": False}, "list": {"source": "~/toolup-list.toml", "auto": True}}
    (data / "settings.json").write_text(json.dumps(settings), encoding="utf-8")


def confirm(app, action, tool):
    """Presses Run in the open question and waits for the task to end."""
    app.press(RUN)
    # The row of the task in a window; the heading over its output in a terminal.
    ended = re.compile(rf"^{tool} {action} .*\b(Succeeded|Failed|Cancelled)\b|{action} {tool}: (Succeeded|Failed|Cancelled)")
    found = app.wait_for(ended, 300)
    status = found.group(1) or found.group(2)
    if status != "Succeeded":
        raise Failure(f"{action} {tool}: {status}")
    print(f"{action} {tool}: {status}")


def missing(app, count):
    """Waits until the scan after a task counts `count` entries of the list as missing."""
    app.wait_for(re.compile(rf"(^|\s)List, {count} missing(\s|$)"), 60)
    print(f"  the list misses {count}")


def tasks(app):
    missing(app, 2)

    app.press(NOT_INSTALLED)
    app.search("bat")
    app.select("bat", INSTALL)
    app.press(INSTALL)
    confirm(app, "Install", "bat")
    said = output(str(bat()), "--version").strip() if bat() else ""
    expect(f"bat, which says {said!r}", said.startswith("bat "))
    missing(app, 1)

    app.press(OWN_LIST)
    app.press(INSTALL_MISSING)
    confirm(app, "Install", "json5")
    expect("json5", package("json5"))
    missing(app, 0)

    app.press(OUTSIDE)
    app.search("semver")
    app.select("semver", UPDATE)
    app.press(UPDATE)
    confirm(app, "Update", "semver")
    now = package("semver")
    expect(f"semver {now}, newer than {OLD_SEMVER}", now and now != OLD_SEMVER)

    for view, name, gone in (
        (OUTSIDE, "semver", lambda: package("semver") is None),
        (OUTSIDE, "json5", lambda: package("json5") is None),
        (INSTALLED, "bat", lambda: bat() is None),
    ):
        app.press(view)
        app.search(name)
        app.select(name, MORE)
        app.press(MORE)
        app.press(UNINSTALL)
        confirm(app, "Uninstall", name)
        expect(f"no {name}", gone())
    missing(app, 2)


def main():
    if len(sys.argv) != 4 or sys.argv[1] not in ("window", "terminal"):
        sys.exit("usage: run.py window|terminal <executable> <directory for logs>")
    if not (os.environ.get("GITHUB_ACTIONS") or os.environ.get("TOOLUP_TEST_MACHINE")):
        sys.exit("run.py installs and uninstalls tools: it runs on GitHub's runners and in a container alone")
    # Windows would write a log in its code page, which lacks what a terminal draws.
    sys.stdout.reconfigure(encoding="utf-8")
    kind, exe, logs = sys.argv[1], Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve()
    logs.mkdir(parents=True, exist_ok=True)
    if kind == "terminal" and WINDOWS:
        from windows_console import Console as App
    elif kind == "terminal":
        from tmux import Tmux as App
    elif WINDOWS:
        from windows_window import Window as App
    else:
        from gtk_window import Window as App

    started = time.monotonic()
    app = None
    try:
        prepare()
        app = App(exe, logs)
        tasks(app)
        code = app.quit()
        if code != 0:
            raise Failure(f"the app ended with {code}")
    except Failure as failure:
        print(f"::error::{failure}")
        if app:
            print("--- What the app shows:")
            print("\n".join(app.texts()))
            app.picture(logs / "failure.png")
        sys.exit(1)
    finally:
        if app:
            app.stop()
    print(f"Every task succeeded and the app quit, after {time.monotonic() - started:.0f} s")


if __name__ == "__main__":
    main()
