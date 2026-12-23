"""Toolup's window on Windows, through UI Automation. Needs comtypes and the desktop of a user who
is signed in, as GitHub's runners have. NSH gives UI Automation a control's testID as its
automation id."""

import ctypes
import subprocess

import comtypes.client
from comtypes import COMError

from control import App, Failure, windows_picture

comtypes.client.GetModule("UIAutomationCore.dll")
from comtypes.gen import UIAutomationClient as UIA  # noqa: E402

# UIAutomationClient.h's numbers.
CHILDREN, DESCENDANTS = 2, 4
INVOKE_PATTERN, VALUE_PATTERN = 10000, 10002
PROCESS_ID, CONTROL_TYPE, NAME, AUTOMATION_ID = 30002, 30003, 30005, 30011
EDIT = 50004
WM_CLOSE = 0x10


def ask(call, otherwise=None):
    """What `call` answers; `otherwise` when the element went while it was read."""
    try:
        return call()
    except COMError:
        return otherwise


def pattern(element, number, interface):
    """The element's control pattern, or None when it has none of this kind."""
    held = ask(lambda: element.GetCurrentPattern(number))
    return held.QueryInterface(interface) if held else None


def invoke(element):
    return pattern(element, INVOKE_PATTERN, UIA.IUIAutomationInvokePattern)


class Window(App):
    def __init__(self, exe, logs):
        self.uia = comtypes.client.CreateObject(UIA.CUIAutomation, interface=UIA.IUIAutomation)
        self.log = open(logs / "app.log", "w", encoding="utf-8")
        self.process = subprocess.Popen([str(exe)], stdout=self.log, stderr=subprocess.STDOUT)

    def windows(self):
        """The app's windows. A menu may be one of its own."""
        mine = self.uia.CreatePropertyCondition(PROCESS_ID, self.process.pid)
        found = ask(lambda: self.uia.GetRootElement().FindAll(CHILDREN, mine))
        return [found.GetElement(i) for i in range(found.Length)] if found else []

    def elements(self, condition=None):
        condition = condition or self.uia.CreateTrueCondition()
        for window in self.windows():
            found = ask(lambda: window.FindAll(DESCENDANTS, condition))
            for i in range(found.Length if found else 0):
                yield found.GetElement(i)

    def those(self, prop, value):
        return self.elements(self.uia.CreatePropertyCondition(prop, value))

    def texts(self):
        return [name for name in (ask(lambda: element.CurrentName) for element in self.elements()) if name]

    def find(self, control):
        found = self.those(AUTOMATION_ID, control.id)
        return next((element for element in found if ask(lambda: element.CurrentIsEnabled)), None)

    def row(self, tool):
        # A row has no name here. Its cell shows the tool's, and of the elements above that text
        # the row is the one that takes a press.
        for text in self.those(NAME, tool):
            above = text
            for _ in range(6):
                above = ask(lambda: self.uia.ControlViewWalker.GetParentElement(above))
                if not above:
                    break
                if invoke(above):
                    return above
        return None

    def press_found(self, element):
        press = invoke(element)
        if not press:
            raise Failure(f"{ask(lambda: element.CurrentAutomationId)!r} takes no press")
        press.Invoke()

    def type_query(self, text):
        if not self.field():
            self.press_found(self.until("the search button", 10, self.search_button))
        field = self.until("the search field", 10, self.field)
        pattern(field, VALUE_PATTERN, UIA.IUIAutomationValuePattern).SetValue(text)

    def search_button(self):
        return next(self.those(AUTOMATION_ID, "search"), None)

    def field(self):
        return next(self.those(CONTROL_TYPE, EDIT), None)

    def alive(self):
        return self.process.poll() is None

    def end(self):
        # What the window's close button sends.
        for window in self.windows():
            ctypes.windll.user32.PostMessageW(window.CurrentNativeWindowHandle, WM_CLOSE, 0, 0)

    def code(self):
        return self.process.returncode

    def stop(self):
        if self.alive():
            self.process.kill()

    def picture(self, path):
        windows_picture(path)
