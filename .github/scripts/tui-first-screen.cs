// Starts the packaged terminal app in a console of its own and reads that console's screen
// until the app's first screen shows "Installed". Then it presses Ctrl+C there and waits for
// the app to end with exit code 0. The Windows counterpart of tui-first-screen.rb, which has a
// pseudo-terminal to read; tui-first-screen.ps1 compiles this file with the C# compiler of
// .NET Framework (C# 5) and runs it.
//
//   tui-first-screen.exe <exe> <seconds> <report>
//
// A program belongs to one console at a time, so this one lets go of its own console before it
// attaches to the app's. It writes its report in UTF-8 to the file <report>: standard output
// would depend on a console and its code page.
using System;
using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

static class FirstScreen
{
    const string Shown = "Installed";
    const uint CreateNewConsole = 0x10;
    const uint WaitObject0 = 0;
    const uint GenericReadWrite = 0xC0000000;
    const uint FileShareReadWrite = 3;
    const uint OpenExisting = 3;
    const ushort KeyEvent = 1;
    const ushort VirtualKeyC = 0x43;
    const ushort ScanCodeC = 0x2E;
    const uint LeftCtrlPressed = 0x8;

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct StartupInfo
    {
        public int cb;
        public string lpReserved, lpDesktop, lpTitle;
        public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2;
        public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ProcessInformation
    {
        public IntPtr hProcess, hThread;
        public uint dwProcessId, dwThreadId;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct Coord
    {
        public short X, Y;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct SmallRect
    {
        public short Left, Top, Right, Bottom;
    }

    [StructLayout(LayoutKind.Sequential)]
    struct ScreenBufferInfo
    {
        public Coord dwSize, dwCursorPosition;
        public short wAttributes;
        public SmallRect srWindow;
        public Coord dwMaximumWindowSize;
    }

    // INPUT_RECORD holding a KEY_EVENT_RECORD: 20 bytes, the key event at offset 4.
    [StructLayout(LayoutKind.Explicit, CharSet = CharSet.Unicode)]
    struct KeyRecord
    {
        [FieldOffset(0)] public ushort EventType;
        [FieldOffset(4)] public int bKeyDown;
        [FieldOffset(8)] public ushort wRepeatCount;
        [FieldOffset(10)] public ushort wVirtualKeyCode;
        [FieldOffset(12)] public ushort wVirtualScanCode;
        [FieldOffset(14)] public char UnicodeChar;
        [FieldOffset(16)] public uint dwControlKeyState;
    }

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool CreateProcessW(string application, StringBuilder commandLine, IntPtr processAttributes,
        IntPtr threadAttributes, bool inheritHandles, uint flags, IntPtr environment, string directory,
        ref StartupInfo startup, out ProcessInformation information);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetExitCodeProcess(IntPtr process, out uint exitCode);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool TerminateProcess(IntPtr process, uint exitCode);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool FreeConsole();

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool AttachConsole(uint processId);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr security,
        uint creation, uint flags, IntPtr template);

    [DllImport("kernel32.dll", SetLastError = true)]
    static extern bool GetConsoleScreenBufferInfo(SafeFileHandle output, out ScreenBufferInfo info);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool ReadConsoleOutputCharacterW(SafeFileHandle output, [Out] char[] characters, uint length,
        Coord start, out uint read);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    static extern bool WriteConsoleInputW(SafeFileHandle input, KeyRecord[] records, uint length, out uint written);

    static int Main(string[] args)
    {
        if (args.Length != 3)
        {
            Console.Error.WriteLine("usage: tui-first-screen.exe <exe> <seconds> <report>");
            return 2;
        }
        using (var report = new StreamWriter(args[2], false, new UTF8Encoding(false)))
        {
            report.AutoFlush = true;
            return Check(args[0], int.Parse(args[1]), report);
        }
    }

    static int Check(string exe, int seconds, TextWriter report)
    {
        var startup = new StartupInfo();
        startup.cb = Marshal.SizeOf(typeof(StartupInfo));
        ProcessInformation app;
        var command = new StringBuilder("\"" + exe + "\"");
        if (!CreateProcessW(exe, command, IntPtr.Zero, IntPtr.Zero, false, CreateNewConsole, IntPtr.Zero, null,
            ref startup, out app))
        {
            report.WriteLine("Could not start {0}: {1}", exe, new Win32Exception().Message);
            return 1;
        }
        report.WriteLine("Started {0} in a console of its own, process {1}", exe, app.dwProcessId);

        string screen = "";
        string problem = null;
        bool shown = false, exited = false;
        var deadline = DateTime.UtcNow.AddSeconds(seconds);
        while (DateTime.UtcNow < deadline)
        {
            if (WaitForSingleObject(app.hProcess, 500) == WaitObject0)
            {
                exited = true;
                break;
            }
            try
            {
                screen = Screen(app.dwProcessId);
                problem = null;
            }
            catch (Win32Exception e)
            {
                // The console may not be ready yet.
                problem = e.Message;
                continue;
            }
            if (screen.Contains(Shown))
            {
                shown = true;
                break;
            }
        }

        report.WriteLine("--- The screen{0}:", shown ? "" : " last read");
        report.WriteLine(screen.TrimEnd());
        report.WriteLine("---");
        if (problem != null)
        {
            report.WriteLine("The last read of the console failed: {0}", problem);
        }
        uint code;
        if (!shown)
        {
            if (exited)
            {
                GetExitCodeProcess(app.hProcess, out code);
                report.WriteLine("The app ended with exit code {0} before its first screen showed \"{1}\"", code, Shown);
            }
            else
            {
                TerminateProcess(app.hProcess, 1);
                report.WriteLine("The first screen did not show \"{0}\" within {1} seconds", Shown, seconds);
            }
            return 1;
        }

        try
        {
            PressCtrlC(app.dwProcessId);
        }
        catch (Win32Exception e)
        {
            TerminateProcess(app.hProcess, 1);
            report.WriteLine("Could not press Ctrl+C in the app's console: {0}", e.Message);
            return 1;
        }
        report.WriteLine("Pressed Ctrl+C");
        if (WaitForSingleObject(app.hProcess, 30000) != WaitObject0)
        {
            TerminateProcess(app.hProcess, 1);
            report.WriteLine("The app was still running 30 seconds after Ctrl+C");
            return 1;
        }
        GetExitCodeProcess(app.hProcess, out code);
        report.WriteLine("The app ended with exit code {0}", code);
        return code == 0 ? 0 : 1;
    }

    // Attaches to the console of `processId`, runs `action` there, and lets go of it again.
    static T Attached<T>(uint processId, Func<T> action)
    {
        FreeConsole();
        if (!AttachConsole(processId))
        {
            throw new Win32Exception();
        }
        try
        {
            return action();
        }
        finally
        {
            FreeConsole();
        }
    }

    static SafeFileHandle Open(string name)
    {
        var handle = CreateFileW(name, GenericReadWrite, FileShareReadWrite, IntPtr.Zero, OpenExisting, 0,
            IntPtr.Zero);
        if (handle.IsInvalid)
        {
            throw new Win32Exception();
        }
        return handle;
    }

    // The visible part of the console's active screen buffer, one line per row.
    static string Screen(uint processId)
    {
        return Attached(processId, () =>
        {
            using (var output = Open("CONOUT$"))
            {
                ScreenBufferInfo info;
                if (!GetConsoleScreenBufferInfo(output, out info))
                {
                    throw new Win32Exception();
                }
                int width = info.dwSize.X;
                var lines = new StringBuilder();
                for (short y = info.srWindow.Top; y <= info.srWindow.Bottom; y++)
                {
                    var row = new char[width];
                    var start = new Coord();
                    start.Y = y;
                    uint read;
                    if (!ReadConsoleOutputCharacterW(output, row, (uint)width, start, out read))
                    {
                        throw new Win32Exception();
                    }
                    lines.AppendLine(new string(row, 0, (int)read).TrimEnd());
                }
                return lines.ToString();
            }
        });
    }

    // Puts Ctrl+C, pressed and released, into the console's input, as the keyboard would.
    static void PressCtrlC(uint processId)
    {
        Attached(processId, () =>
        {
            using (var input = Open("CONIN$"))
            {
                var down = new KeyRecord();
                down.EventType = KeyEvent;
                down.bKeyDown = 1;
                down.wRepeatCount = 1;
                down.wVirtualKeyCode = VirtualKeyC;
                down.wVirtualScanCode = ScanCodeC;
                down.UnicodeChar = '\u0003';
                down.dwControlKeyState = LeftCtrlPressed;
                var up = down;
                up.bKeyDown = 0;
                uint written;
                if (!WriteConsoleInputW(input, new[] { down, up }, 2, out written) || written != 2)
                {
                    throw new Win32Exception();
                }
            }
            return 0;
        });
    }
}
