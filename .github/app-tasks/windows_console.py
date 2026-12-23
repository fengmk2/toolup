"""Toolup in a Windows console of its own, whose screen this reads and whose input it writes, as
tui-first-screen.cs does. A program belongs to one console at a time: this one lets go of its own
to attach to the app's, and of that again after each look, so that no command it runs lands there.
"""

import ctypes
import subprocess
import time
from ctypes import wintypes

from control import Failure, Screen, windows_picture

# As much as a screen of 1024 by 768 shows, the runners'.
COLUMNS, LINES = 120, 42

GENERIC_READ_WRITE = 0xC0000000
FILE_SHARE_READ_WRITE = 3
OPEN_EXISTING = 3
INVALID_HANDLE = ctypes.c_void_p(-1).value
KEY_EVENT, MOUSE_EVENT = 1, 2
LEFT_BUTTON = 1
LEFT_CTRL_PRESSED = 8
# A key's virtual key code, its character and the modifiers held with it.
KEYS = {"Tab": (0x09, "\t", 0), "BSpace": (0x08, "\b", 0), "End": (0x23, "\0", 0), "C-c": (0x43, "\x03", LEFT_CTRL_PRESSED)}

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
user32 = ctypes.WinDLL("user32", use_last_error=True)


class ScreenBufferInfo(ctypes.Structure):
    _fields_ = [
        ("size", wintypes._COORD),
        ("cursor", wintypes._COORD),
        ("attributes", wintypes.WORD),
        ("window", wintypes.SMALL_RECT),
        ("largest", wintypes._COORD),
    ]


class KeyRecord(ctypes.Structure):
    _fields_ = [
        ("down", wintypes.BOOL),
        ("repeat", wintypes.WORD),
        ("key", wintypes.WORD),
        ("scan", wintypes.WORD),
        ("character", wintypes.WCHAR),
        ("modifiers", wintypes.DWORD),
    ]


class MouseRecord(ctypes.Structure):
    _fields_ = [
        ("position", wintypes._COORD),
        ("buttons", wintypes.DWORD),
        ("modifiers", wintypes.DWORD),
        ("flags", wintypes.DWORD),
    ]


class Event(ctypes.Union):
    _fields_ = [("key", KeyRecord), ("mouse", MouseRecord)]


class InputRecord(ctypes.Structure):
    _fields_ = [("type", wintypes.WORD), ("event", Event)]


kernel32.CreateFileW.restype = wintypes.HANDLE
kernel32.CreateFileW.argtypes = [
    wintypes.LPCWSTR,
    wintypes.DWORD,
    wintypes.DWORD,
    wintypes.LPVOID,
    wintypes.DWORD,
    wintypes.DWORD,
    wintypes.HANDLE,
]
kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
kernel32.GetConsoleScreenBufferInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(ScreenBufferInfo)]
kernel32.ReadConsoleOutputCharacterW.argtypes = [
    wintypes.HANDLE,
    wintypes.LPWSTR,
    wintypes.DWORD,
    wintypes._COORD,
    ctypes.POINTER(wintypes.DWORD),
]
kernel32.WriteConsoleInputW.argtypes = [
    wintypes.HANDLE,
    ctypes.POINTER(InputRecord),
    wintypes.DWORD,
    ctypes.POINTER(wintypes.DWORD),
]
user32.VkKeyScanW.argtypes = [wintypes.WCHAR]


def done(answer):
    """Raises what Windows says when a call answers 0."""
    if not answer:
        raise ctypes.WinError(ctypes.get_last_error())


def key(code, character, modifiers):
    """A key pressed and released."""
    records = []
    for down in (1, 0):
        record = InputRecord(type=KEY_EVENT)
        record.event.key = KeyRecord(down, 1, code, 0, character, modifiers)
        records.append(record)
    return records


class Attached:
    """The app's console, for the length of a `with`: `with Attached(pid, "CONOUT$") as handle`."""

    def __init__(self, pid, name):
        self.pid, self.name = pid, name

    def __enter__(self):
        kernel32.FreeConsole()
        done(kernel32.AttachConsole(self.pid))
        self.handle = kernel32.CreateFileW(
            self.name, GENERIC_READ_WRITE, FILE_SHARE_READ_WRITE, None, OPEN_EXISTING, 0, None
        )
        if self.handle == INVALID_HANDLE:
            problem = ctypes.WinError(ctypes.get_last_error())
            kernel32.FreeConsole()
            raise problem
        return self.handle

    def __exit__(self, *_):
        kernel32.CloseHandle(self.handle)
        kernel32.FreeConsole()


class Console(Screen):
    def __init__(self, exe, logs):
        # cmd ends with the app's exit code. `mode` gives the console its size first.
        self.process = subprocess.Popen(
            f'cmd.exe /s /c "mode con cols={COLUMNS} lines={LINES} & "{exe}""',
            creationflags=subprocess.CREATE_NEW_CONSOLE,
        )
        self.top = 0

    def attached(self, name, use):
        """What `use` makes of the console's handle. It is not there at once, nor once the app
        ends: this tries for some seconds."""
        deadline = time.monotonic() + 10
        while True:
            try:
                with Attached(self.process.pid, name) as handle:
                    return use(handle)
            except OSError as problem:
                if not self.alive() or time.monotonic() > deadline:
                    raise Failure(f"the app's console: {problem}") from problem
            time.sleep(0.2)

    def lines(self):
        """The visible part of the console, one text per row."""

        def read(handle):
            info = ScreenBufferInfo()
            done(kernel32.GetConsoleScreenBufferInfo(handle, ctypes.byref(info)))
            self.top = info.window.Top
            rows = []
            for y in range(info.window.Top, info.window.Bottom + 1):
                row = ctypes.create_unicode_buffer(info.size.X + 1)
                count = wintypes.DWORD()
                done(
                    kernel32.ReadConsoleOutputCharacterW(
                        handle, row, info.size.X, wintypes._COORD(0, y), ctypes.byref(count)
                    )
                )
                rows.append(row[: count.value].rstrip())
            return rows

        return self.attached("CONOUT$", read) if self.alive() else []

    def write(self, records):
        def put(handle):
            count = wintypes.DWORD()
            done(
                kernel32.WriteConsoleInputW(
                    handle, (InputRecord * len(records))(*records), len(records), ctypes.byref(count)
                )
            )

        self.attached("CONIN$", put)
        time.sleep(0.05)

    def click(self, x, y):
        records = []
        for buttons in (LEFT_BUTTON, 0):
            record = InputRecord(type=MOUSE_EVENT)
            record.event.mouse = MouseRecord(wintypes._COORD(x, y + self.top), buttons, 0, 0)
            records.append(record)
        self.write(records)

    def type(self, text):
        for character in text:
            self.write(key(user32.VkKeyScanW(character) & 0xFF, character, 0))

    def keys(self, *names):
        for name in names:
            self.write(key(*KEYS[name]))

    def alive(self):
        return self.process.poll() is None

    def code(self):
        return self.process.returncode

    def stop(self):
        if self.alive():
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(self.process.pid)], capture_output=True)

    def picture(self, path):
        windows_picture(path)
