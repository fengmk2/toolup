// Asks a running app to quit, as its Quit menu item does: NSRunningApplication.terminate(),
// which the app answers as it would the user's Quit. Exits 1 when no app runs with that pid
// or the request cannot be sent.
//
//     swiftc -O macos-quit.swift -o quit
//     ./quit <pid>

import AppKit

guard CommandLine.arguments.count == 2, let pid = Int32(CommandLine.arguments[1]) else {
    FileHandle.standardError.write("usage: quit <pid>\n".data(using: .utf8)!)
    exit(2)
}
guard let app = NSRunningApplication(processIdentifier: pid) else {
    FileHandle.standardError.write("no app runs with pid \(pid)\n".data(using: .utf8)!)
    exit(1)
}
if !app.terminate() {
    FileHandle.standardError.write("could not ask \(app.localizedName ?? "the app") to quit\n".data(using: .utf8)!)
    exit(1)
}
print("asked \(app.localizedName ?? "the app") to quit")
