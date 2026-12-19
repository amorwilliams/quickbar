import Foundation

/// How to open a path without macOS mistaking a folder for an app.
///
/// The Quickbar data directory is `~/Library/Application Support/com.quickbar.app`
/// — it ends in `.app`, so `NSWorkspace.open(_:)` treats it as an application
/// bundle and shows「com.quickbar 可能已损坏或不完整」. Folders must be revealed
/// in Finder instead of launched.
public enum PathOpenLogic: Sendable {
    public enum Action: Equatable, Sendable {
        /// Reveal the folder in Finder (select it), never launch it.
        case revealInFinder
        /// Open the file with its default application.
        case openWithDefaultApp
    }

    public static func action(forPath path: String, isDirectory: Bool) -> Action {
        if path.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            return .revealInFinder
        }
        return isDirectory ? .revealInFinder : .openWithDefaultApp
    }

    public static func isDirectory(_ path: String) -> Bool {
        var isDir: ObjCBool = false
        let exists = FileManager.default.fileExists(atPath: path, isDirectory: &isDir)
        return exists && isDir.boolValue
    }

    /// Folder names ending in `.app` that are not real bundles (our data dir).
    public static func looksLikeAppBundleName(_ path: String) -> Bool {
        URL(fileURLWithPath: path).lastPathComponent.lowercased().hasSuffix(".app")
    }
}
