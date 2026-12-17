import AppKit

// Only one Quickbar GUI instance may run. A second launch activates the
// existing one and exits so we never stack two panels / menu bar items.
let myPID = ProcessInfo.processInfo.processIdentifier
let existing = NSWorkspace.shared.runningApplications.first { app in
    guard app.processIdentifier != myPID else { return false }
    if app.bundleIdentifier == "com.quickbar.desktop" { return true }
    let name = app.localizedName ?? ""
    let path = app.executableURL?.path ?? ""
    return name == "Quickbar" && (path.hasSuffix("/Quickbar") || path.contains("Quickbar.app"))
}
if let existing {
    existing.activate(options: [])
    exit(0)
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()
