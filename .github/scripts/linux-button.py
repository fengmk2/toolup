"""Finds a button of a running app by its text and the text beside it, through AT-SPI, and
presses it as a screen reader does, or only waits for it to show. Exits 1 when the button does
not show in time, after printing what the app shows.

    python3 linux-button.py press <pid> <text beside it> <button> <seconds>
    python3 linux-button.py wait <pid> <text beside it> <button> <seconds>

GTK does not hand NSH's testID to AT-SPI, so the text beside the button tells it from others of
the same name: a tool's row has an "Update" of its own. Needs python3-gi, gir1.2-atspi-2.0 and
a session bus with at-spi2-core.
"""

import os
import sys
import time
import warnings

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

# at-spi2-core 2.52 calls get_action_name deprecated and has no other call for the name.
warnings.filterwarnings("ignore", category=DeprecationWarning)

# How far above the text to look for the button: the card holds both a few views down.
LEVELS = 4


def name(node):
    try:
        return node.get_name() or ""
    except GLib.Error:
        return ""


def children(node):
    try:
        found = [node.get_child_at_index(i) for i in range(node.get_child_count())]
    except GLib.Error:  # The view went while it was read.
        return []
    return [child for child in found if child]


def walk(node, above=()):
    """Each element under `node` with those above it, nearest first."""
    yield node, above
    for child in children(node):
        yield from walk(child, (node, *above))


def press_action(node):
    """The index of NSH's press among the element's actions; None when it takes none."""
    try:
        for i in range(node.get_n_actions()):
            if node.get_action_name(i) == "nsh.activate":
                return i
    except GLib.Error:
        pass
    return None


def windows(pid):
    for app in children(Atspi.get_desktop(0)):
        try:
            if app.get_process_id() == pid:
                yield app
        except GLib.Error:
            continue


def find(pid, beside, button):
    """The button named `button`, or with that text in it, nearest to the text `beside`."""
    for app in windows(pid):
        for text, above in walk(app):
            if name(text) != beside:
                continue
            for card in above[:LEVELS]:
                for node, _ in walk(card):
                    action = press_action(node)
                    if action is not None and any(name(part) == button for part, _ in walk(node)):
                        return node, action
    return None


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def main():
    if len(sys.argv) != 6 or sys.argv[1] not in ("press", "wait"):
        sys.exit("usage: linux-button.py press|wait <pid> <text beside it> <button> <seconds>")
    ask, pid, beside, button, seconds = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4], float(sys.argv[5])
    Atspi.init()
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        found = find(pid, beside, button)
        if found and ask == "wait":
            print(f"{button!r} shows beside {beside!r}")
            return
        if found:
            node, action = found
            if not node.do_action(action):
                sys.exit(f"{button!r} did not take the press")
            print(f"pressed {button!r} beside {beside!r}")
            return
        if not alive(pid):
            sys.exit(f"the app ended before {button!r} showed")
        time.sleep(0.5)
    for app in windows(pid):
        for node, above in walk(app):
            if name(node):
                print(f"  {'  ' * len(above)}{node.get_role_name()} {name(node)}")
    sys.exit(f"{button!r} did not show beside {beside!r} within {seconds:.0f} seconds")


main()
