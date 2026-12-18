import Foundation

/// Canonical menu-bar item titles. Startup diagnostics live in Settings → 维护.
public enum MenuBarLayout: Sendable {
    public static let titles: [String?] = [
        "打开 Quickbar",
        nil,
        "设置",
        "检查更新…",
        nil,
        "完全退出…",
        "退出",
    ]
}
