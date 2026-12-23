"""Toolup's window on Linux, through AT-SPI, on an X display such as Xvfb's. Needs python3-gi,
gir1.2-atspi-2.0, xdotool, imagemagick and a session bus with at-spi2-core (dbus-run-session).

GTK does not hand NSH's testID to AT-SPI, so names and roles tell the controls apart. The rows of
a table take no press there: xdotool clicks them.
"""

import subprocess
import time
import warnings

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib  # noqa: E402

from control import App, Failure  # noqa: E402

# at-spi2-core 2.52 calls get_action_name deprecated and has no other call for the name.
warnings.filterwarnings("ignore", category=DeprecationWarning)


def ask(call, otherwise=None):
    """What `call` answers; `otherwise` when the view went while it was read."""
    try:
        return call()
    except GLib.Error:
        return otherwise


def children(node):
    count = ask(node.get_child_count, 0)
    return [child for child in (ask(lambda: node.get_child_at_index(i)) for i in range(count)) if child]


def walk(node):
    yield node
    for child in children(node):
        yield from walk(child)


def name(node):
    return ask(node.get_name) or ""


def role(node):
    return ask(node.get_role_name) or ""


def press_action(node):
    """The index of NSH's press among the element's actions, or None."""
    for i in range(ask(node.get_n_actions, 0)):
        if ask(lambda: node.get_action_name(i)) == "nsh.activate":
            return i
    return None


class Window(App):
    def __init__(self, exe, logs):
        Atspi.init()
        self.log = open(logs / "app.log", "w", encoding="utf-8")
        self.process = subprocess.Popen([str(exe)], stdout=self.log, stderr=subprocess.STDOUT)

    def nodes(self):
        for app in children(Atspi.get_desktop(0)):
            if ask(app.get_process_id) == self.process.pid:
                yield from walk(app)

    def texts(self):
        return [name(node) for node in self.nodes() if name(node)]

    def find(self, control):
        # "Install" is also how "Install this way" begins: the whole name first.
        presses = [node for node in self.nodes() if name(node).startswith(control.name) and press_action(node) is not None]
        return next((node for node in presses if name(node) == control.name), presses[0] if presses else None)

    def row(self, tool):
        return next((node for node in self.nodes() if role(node) == "table row" and name(node).startswith(f"{tool} ")), None)

    def press_found(self, node):
        action = press_action(node)
        if action is not None:
            if not ask(lambda: node.do_action(action)):
                raise Failure(f"{name(node)!r} did not take the press")
            return
        self.click(node)

    def click(self, node):
        # Within the window, which an X display without a window manager shows at its corner.
        box = node.get_extents(Atspi.CoordType.WINDOW)
        x, y = box.x + box.width // 3, box.y + box.height // 2
        subprocess.run(["xdotool", "mousemove", str(x), str(y), "click", "1"], check=True)

    def type_query(self, text):
        if self.query:
            # The button closes the field and forgets what is in it.
            self.press_found(self.until("the search button", 10, self.search_button))
            self.until("the closed search field", 10, lambda: not self.field())
        self.press_found(self.until("the search button", 10, self.search_button))
        self.click(self.until("the search field", 10, self.field))
        time.sleep(0.3)
        subprocess.run(["xdotool", "type", "--delay", "40", text], check=True)

    def search_button(self):
        return next((node for node in self.nodes() if name(node) == "Search by name" and press_action(node) is not None), None)

    def field(self):
        return next((node for node in self.nodes() if role(node) in ("text", "entry", "text box")), None)

    def alive(self):
        return self.process.poll() is None

    def end(self):
        # NSH quits on the first SIGTERM as its Quit item does.
        self.process.terminate()

    def code(self):
        return self.process.returncode

    def stop(self):
        if self.alive():
            self.process.kill()

    def picture(self, path):
        subprocess.run(["import", "-window", "root", str(path)], check=False)
