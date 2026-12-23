"""What run.py asks of an app, whichever way it is driven."""

import re
import subprocess
import time
from collections import namedtuple

# One thing to press. `id`: its testID, which Windows gives as the automation id. `name`: how its
# accessible name begins, which is all that GTK gives. `text`: a pattern for its text in a terminal.
Control = namedtuple("Control", "id name text")


class Failure(Exception):
    """A step that did not go as it does for a user."""


def windows_picture(path):
    """Keeps a picture of the screen on Windows."""
    script = f"""
        Add-Type -AssemblyName System.Windows.Forms, System.Drawing
        $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
        $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
        [System.Drawing.Graphics]::FromImage($bitmap).CopyFromScreen($bounds.Location, [System.Drawing.Point]::Empty, $bounds.Size)
        $bitmap.Save('{path}')
    """
    subprocess.run(["powershell", "-NoProfile", "-Command", script], creationflags=subprocess.CREATE_NO_WINDOW)


class App:
    """A running Toolup. A subclass gives texts, find, press_found, row, type_query, alive, end,
    stop and picture."""

    query = ""

    def until(self, what, seconds, look):
        """The first answer of `look` that is not None or False."""
        deadline = time.monotonic() + seconds
        while True:
            found = look()
            if found:
                return found
            if not self.alive():
                raise Failure(f"the app ended while it was to show {what}")
            if time.monotonic() > deadline:
                raise Failure(f"no {what} within {seconds} seconds")
            time.sleep(0.3)

    def wait_for(self, pattern, seconds):
        """Waits for a text that `pattern` matches, and gives the match."""
        return self.until(
            f"text like {pattern.pattern!r}",
            seconds,
            lambda: next(filter(None, (pattern.search(text) for text in self.texts())), None),
        )

    def press(self, control, seconds=30):
        self.press_found(self.until(control.name, seconds, lambda: self.find(control)))
        print(f"pressed {control.name}")

    def search(self, text):
        """Leaves `text` alone in the search field."""
        if text != self.query:
            self.type_query(text)
            self.query = text

    def select(self, name, control):
        """Presses the row of `name` until its page shows `control`: a table that is built again
        after a scan can miss a press."""
        for _ in range(4):
            self.press_found(self.until(f"row of {name}", 30, lambda: self.row(name)))
            try:
                self.until(control.name, 5, lambda: self.find(control))
            except Failure:
                if not self.alive():
                    raise
                continue
            print(f"selected {name}")
            return
        raise Failure(f"the page of {name} shows no {control.name}")

    def quit(self):
        """Quits as a user does, and gives the exit code."""
        self.end()
        deadline = time.monotonic() + 30
        while self.alive():
            if time.monotonic() > deadline:
                raise Failure("the app still ran 30 seconds after it was to quit")
            time.sleep(0.2)
        return self.code()


class Screen(App):
    """An app in a terminal: a grid of characters to read, a mouse and a keyboard. A subclass gives
    lines, click, type and keys."""

    def texts(self):
        return self.lines()

    def at(self, pattern):
        """The column and the line where `pattern` first matches, from 0."""
        for y, line in enumerate(self.lines()):
            found = re.search(pattern, line)
            if found:
                return found.start(), y
        return None

    def find(self, control):
        return self.at(control.text)

    def row(self, name):
        # A package may have the mark "(not on the list)" behind its name.
        return self.at(rf"^{re.escape(name)}(?=\s\s| \()")

    def press_found(self, place):
        self.click(*place)

    def type_query(self, text):
        # The field shows the query, or this hint without one.
        shown = re.escape(self.query or "Search by name")
        x, y = self.until("the search field", 30, lambda: self.at(rf"(?<=^ ){shown}\s*$|(?<=\s\s){shown}\s*$"))
        self.click(x, y)
        self.keys("End", *["BSpace"] * len(self.query))
        self.type(text)
        self.until(f"{text} in the search field", 10, lambda: self.at(rf"(?<=\s){re.escape(text)}\s*$"))

    def end(self):
        # Ctrl+C copies while a table with a selected row has the keyboard: Tab leaves the table.
        self.keys("Tab", "C-c")
