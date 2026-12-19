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

    /// Standard Edit menu. Without it AppKit never dispatches ⌘A/⌘C/⌘V/⌘X/⌘Z —
    /// key equivalents are menu-driven, so the Spotlight search field could not
    /// select all (or the chat copy text) even though the field editor supports it.
    public struct EditMenuItem: Equatable, Sendable {
        public let title: String
        /// Selector name; AppKit resolves it against the responder chain.
        public let selector: String
        public let key: String
        public let shift: Bool

        public init(_ title: String, _ selector: String, _ key: String, shift: Bool = false) {
            self.title = title
            self.selector = selector
            self.key = key
            self.shift = shift
        }
    }

    public static let editMenuTitle = "编辑"

    public static let editMenuItems: [EditMenuItem] = [
        EditMenuItem("撤销", "undo:", "z"),
        EditMenuItem("重做", "redo:", "z", shift: true),
        EditMenuItem("剪切", "cut:", "x"),
        EditMenuItem("拷贝", "copy:", "c"),
        EditMenuItem("粘贴", "paste:", "v"),
        EditMenuItem("全选", "selectAll:", "a"),
    ]
}
