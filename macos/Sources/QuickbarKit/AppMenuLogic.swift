import Foundation

/// AppKit main-menu specs that are awkward to regression-test from UI code.
public enum AppMenuLogic: Sendable {
    public static let fileMenuTitle = "文件"
    public static let closeWindowTitle = "关闭窗口"
    /// Standard macOS Close key equivalent (paired with the Command modifier).
    public static let closeKeyEquivalent = "w"

    /// Whether ⌘W / File > Close should call `performClose` on the key window.
    ///
    /// Spotlight is a nonactivating `NSPanel` and must not be closed this way;
    /// Settings / Wizard are titled + closable document windows.
    public static func shouldPerformCloseOnKeyWindow(
        isPanel: Bool,
        isVisible: Bool,
        isClosable: Bool,
        isTitled: Bool
    ) -> Bool {
        guard isVisible, isClosable, isTitled, !isPanel else { return false }
        return true
    }
}
