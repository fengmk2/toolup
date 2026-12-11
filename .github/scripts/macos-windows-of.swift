// Prints the on-screen windows of a process, one line each: its bounds and its title.
// Exits 1 when the process has none.
//
//     swiftc -O macos-windows-of.swift -o windows-of
//     ./windows-of <pid>
//
// The window list needs no permission. Without the screen recording permission macOS leaves
// out the titles, so a line can end in an empty title.

import CoreGraphics
import Foundation

guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else {
    FileHandle.standardError.write("usage: windows-of <pid>\n".data(using: .utf8)!)
    exit(2)
}

let options: CGWindowListOption = [.optionOnScreenOnly, .excludeDesktopElements]
let all = CGWindowListCopyWindowInfo(options, kCGNullWindowID) as? [[String: Any]] ?? []
// Layer 0 holds the ordinary windows; menus and the menu bar items sit on other layers.
let windows = all.filter {
    ($0[kCGWindowOwnerPID as String] as? Int32) == pid && ($0[kCGWindowLayer as String] as? Int) == 0
}

for window in windows {
    let bounds = window[kCGWindowBounds as String] as? [String: Any] ?? [:]
    let width = bounds["Width"] as? Double ?? 0
    let height = bounds["Height"] as? Double ?? 0
    let title = window[kCGWindowName as String] as? String ?? ""
    print("\(Int(width))x\(Int(height)) \(title)")
}
exit(windows.isEmpty ? 1 : 0)
