import AppKit

// Only one Quickbar GUI instance may run per bundle id. A second launch of the
// same bundle activates the existing one and exits. Alternate bundles (e.g.
// com.quickbar.v010dev for local screenshots) may run beside production.
let myPID = ProcessInfo.processInfo.processIdentifier
let myExecPath = Bundle.main.executableURL?.path
    ?? CommandLine.arguments.first
    ?? ""
let myBundleId: String? = {
    if let id = Bundle.main.bundleIdentifier, !id.isEmpty { return id }
    if let id = Bundle.main.object(forInfoDictionaryKey: kCFBundleIdentifierKey as String) as? String,
       !id.isEmpty {
        return id
    }
    // When the binary is exec'd directly, Bundle.main can miss Info.plist —
    // walk up to the enclosing .app.
    var url = URL(fileURLWithPath: myExecPath).resolvingSymlinksInPath()
    for _ in 0..<5 {
        if url.pathExtension == "app" {
            let info = url.appendingPathComponent("Contents/Info.plist")
            if let dict = NSDictionary(contentsOf: info) as? [String: Any],
               let id = dict["CFBundleIdentifier"] as? String,
               !id.isEmpty {
                return id
            }
        }
        let parent = url.deletingLastPathComponent()
        if parent.path == url.path { break }
        url = parent
    }
    return nil
}()
let existing = NSWorkspace.shared.runningApplications.first { app in
    guard app.processIdentifier != myPID else { return false }
    // Strict same-bundle match only. Name-based matching would wrongly treat a
    // v010dev (or any alternate) build as a duplicate of production Quickbar.
    if let myBundleId, let other = app.bundleIdentifier {
        return other == myBundleId
    }
    // Last resort when neither side has a bundle id: same executable path.
    if let myExecPath = Bundle.main.executableURL?.path,
       let otherPath = app.executableURL?.path {
        return otherPath == myExecPath
    }
    return false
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
