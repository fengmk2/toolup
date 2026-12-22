// Finds a button of a running app by its testID, which NSH gives AppKit as the accessibility
// identifier, and presses it as VoiceOver does (AXPress), or only waits for it to show.
// Exits 1 when the button does not show in time, after printing what the app shows.
//
//     swiftc -O macos-button.swift -o button
//     ./button press <pid> <testID> <seconds>
//     ./button wait <pid> <testID> <seconds>
//
// macOS lets a process read another app's elements only with the accessibility permission,
// which GitHub's runners give to what a job starts.

import ApplicationServices
import Foundation

func fail(_ message: String, _ code: Int32 = 1) -> Never {
    FileHandle.standardError.write((message + "\n").data(using: .utf8)!)
    exit(code)
}

let arguments = CommandLine.arguments
guard arguments.count == 5, ["press", "wait"].contains(arguments[1]),
    let pid = Int32(arguments[2]), let seconds = Double(arguments[4])
else {
    fail("usage: button press|wait <pid> <testID> <seconds>", 2)
}
let id = arguments[3]
guard AXIsProcessTrusted() else {
    fail("no accessibility permission: the app's buttons cannot be read")
}

func value(_ element: AXUIElement, _ name: String) -> AnyObject? {
    var value: AnyObject?
    return AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success ? value : nil
}

/// `element` and what is in it, top down, until `visit` returns true.
func walk(_ element: AXUIElement, _ visit: (AXUIElement) -> Bool) -> AXUIElement? {
    if visit(element) { return element }
    for child in value(element, kAXChildrenAttribute) as? [AXUIElement] ?? [] {
        if let found = walk(child, visit) { return found }
    }
    return nil
}

let app = AXUIElementCreateApplication(pid)
let windows = { value(app, kAXWindowsAttribute) as? [AXUIElement] ?? [] }
let deadline = Date().addingTimeInterval(seconds)
while Date() < deadline {
    for window in windows() {
        guard let button = walk(window, { value($0, kAXIdentifierAttribute) as? String == id }) else { continue }
        if arguments[1] == "wait" {
            print("\(id) shows")
            exit(0)
        }
        let result = AXUIElementPerformAction(button, kAXPressAction as CFString)
        if result != .success { fail("\(id) did not take the press: AXError \(result.rawValue)") }
        print("pressed \(id)")
        exit(0)
    }
    if kill(pid, 0) != 0 { fail("the app ended before \(id) showed") }
    Thread.sleep(forTimeInterval: 0.5)
}

for window in windows() {
    _ = walk(window) { element in
        let role = value(element, kAXRoleAttribute) as? String ?? "?"
        let texts = [kAXIdentifierAttribute, kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute]
            .compactMap { value(element, $0) as? String }.filter { !$0.isEmpty }
        if !texts.isEmpty { print("  \(role) \(texts.joined(separator: " | "))") }
        return false
    }
}
fail("\(id) did not show within \(Int(seconds)) seconds")
