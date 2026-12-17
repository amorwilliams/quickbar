import Foundation

public enum AppVersion {
    /// Reads `CFBundleShortVersionString` from the given bundle.
    /// Falls back to `0.0.0-dev` when running via `swift run` without a packaged Info.plist.
    public static func current(bundle: Bundle = .main) -> String {
        if let raw = bundle.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String {
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty {
                return trimmed
            }
        }
        return "0.0.0-dev"
    }
}
