import AppKit
import QuickbarKit

// One Quickbar GUI per machine. A second launch — including a copy of the app
// with a different bundle id (local dev/screenshot builds) — activates the
// running one and exits. Deliberate side-by-side runs need
// QUICKBAR_ALLOW_MULTI=1.
let myPID = ProcessInfo.processInfo.processIdentifier
let myExecPath = Bundle.main.executableURL?.path
    ?? CommandLine.arguments.first
    ?? ""
let myBundleId: String? = {
    if let id = Bundle.main.bundleIdentifier, !id.isEmpty { return id }
    if let id = Bundle.main.object(forInfoDictionaryKey: kCFBundleIdentifierKey as String) as? String,
       !id.isEmpty
    {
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
               !id.isEmpty
            {
                return id
            }
        }
        let parent = url.deletingLastPathComponent()
        if parent.path == url.path { break }
        url = parent
    }
    return nil
}()

if !SingleInstanceLogic.allowsMultipleInstances(environment: ProcessInfo.processInfo.environment) {
    let candidates = NSWorkspace.shared.runningApplications.map { app in
        SingleInstanceLogic.Candidate(
            pid: app.processIdentifier,
            bundleId: app.bundleIdentifier,
            executablePath: app.executableURL?.path
        )
    }
    if let existing = SingleInstanceLogic.shouldDefer(
        myPID: myPID,
        myBundleId: myBundleId,
        myExecutablePath: myExecPath,
        others: candidates
    ), let app = NSRunningApplication(processIdentifier: existing.pid)
    {
        app.activate(options: [])
        exit(0)
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.accessory)
app.run()