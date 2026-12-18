import Foundation

/// One Quickbar GUI per machine, not just per bundle id.
///
/// The old guard compared bundle identifiers only, so a copy of the app with a
/// different id (local dev/screenshot builds such as `com.quickbar.v010dev`)
/// happily ran beside the installed one — two menu-bar icons, two panels, two
/// daemons. Any second Quickbar GUI now defers to the running one unless it was
/// started with `QUICKBAR_ALLOW_MULTI=1`.
public enum SingleInstanceLogic: Sendable {
    public struct Candidate: Equatable, Sendable {
        public let pid: Int32
        public let bundleId: String?
        public let executablePath: String?

        public init(pid: Int32, bundleId: String?, executablePath: String?) {
            self.pid = pid
            self.bundleId = bundleId
            self.executablePath = executablePath
        }
    }

    /// Env flag that lets a deliberate second instance run (dev screenshots).
    public static let allowMultiEnv = "QUICKBAR_ALLOW_MULTI"

    public static func allowsMultipleInstances(environment: [String: String]) -> Bool {
        environment[allowMultiEnv] == "1"
    }

    /// True when this process should activate `candidate` and exit.
    public static func shouldDefer(
        myPID: Int32,
        myBundleId: String?,
        myExecutablePath: String,
        others: [Candidate]
    ) -> Candidate? {
        let myExec = normalized(myExecutablePath)
        for other in others where other.pid != myPID {
            if let myBundleId, let theirs = other.bundleId, !myBundleId.isEmpty, theirs == myBundleId {
                return other
            }
            guard let path = other.executablePath, !path.isEmpty else { continue }
            let theirExec = normalized(path)
            if !myExec.isEmpty, theirExec == myExec { return other }
            // Different bundle id, but still a Quickbar GUI bundle: the installed
            // app and any dev copy of it must not both run.
            if isQuickbarGUIBundle(theirExec) { return other }
        }
        return nil
    }

    private static func normalized(_ path: String) -> String {
        URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path
    }

    /// `…/Quickbar.app/Contents/MacOS/Quickbar` — the GUI executable of any
    /// copy of this app (renamed copies included, e.g. `QBCheck.app`).
    public static func isQuickbarGUIBundle(_ executablePath: String) -> Bool {
        let parts = executablePath.split(separator: "/").map(String.init)
        guard let binary = parts.last, binary == "Quickbar" else { return false }
        return parts.contains { $0.hasSuffix(".app") }
    }
}