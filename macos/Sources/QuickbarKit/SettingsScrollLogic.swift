import CoreGraphics
import Foundation

/// Pure scroll policy for the Settings window (testable without AppKit).
///
/// Covers viewport overflow, wheel/offset clamping, and the hide/show
/// reset state machine so reopening Settings starts at the top.
public enum SettingsScrollLogic {
    public static let contentTopID = "settings-content-top"
    public static let overflowSlop: CGFloat = 0.5

    public enum VisibilityEvent: String, Equatable, Sendable {
        case shown
        case hidden
        case tabChanged
    }

    /// Hide and re-show both snap back to the top. Tab switches keep offset
    /// unless a later policy asks for a reset.
    public static func shouldResetOffset(on event: VisibilityEvent) -> Bool {
        switch event {
        case .shown, .hidden:
            return true
        case .tabChanged:
            return false
        }
    }

    public static func canScroll(documentHeight: CGFloat, viewportHeight: CGFloat) -> Bool {
        documentHeight > viewportHeight + overflowSlop
    }

    public static func maxOffset(documentHeight: CGFloat, viewportHeight: CGFloat) -> CGFloat {
        max(0, documentHeight - viewportHeight)
    }

    public static func clampOffset(
        _ offset: CGFloat,
        documentHeight: CGFloat,
        viewportHeight: CGFloat
    ) -> CGFloat {
        min(max(0, offset), maxOffset(documentHeight: documentHeight, viewportHeight: viewportHeight))
    }

    /// Apply a vertical wheel delta. AppKit positive `deltaY` moves content down
    /// (toward the top), so the stored offset decreases.
    public static func offsetAfterWheel(
        current: CGFloat,
        deltaY: CGFloat,
        documentHeight: CGFloat,
        viewportHeight: CGFloat
    ) -> CGFloat {
        clampOffset(
            current - deltaY,
            documentHeight: documentHeight,
            viewportHeight: viewportHeight
        )
    }

    public struct Session: Equatable, Sendable {
        public var offset: CGFloat
        public var isVisible: Bool
        public var documentHeight: CGFloat
        public var viewportHeight: CGFloat

        public init(
            offset: CGFloat = 0,
            isVisible: Bool = false,
            documentHeight: CGFloat = 0,
            viewportHeight: CGFloat = 0
        ) {
            self.offset = offset
            self.isVisible = isVisible
            self.documentHeight = documentHeight
            self.viewportHeight = viewportHeight
        }

        public var canScroll: Bool {
            SettingsScrollLogic.canScroll(
                documentHeight: documentHeight,
                viewportHeight: viewportHeight
            )
        }

        public mutating func apply(_ event: VisibilityEvent) {
            switch event {
            case .shown:
                isVisible = true
            case .hidden:
                isVisible = false
            case .tabChanged:
                break
            }
            if SettingsScrollLogic.shouldResetOffset(on: event) {
                offset = 0
            } else {
                offset = SettingsScrollLogic.clampOffset(
                    offset,
                    documentHeight: documentHeight,
                    viewportHeight: viewportHeight
                )
            }
        }

        public mutating func scroll(
            deltaY: CGFloat,
            documentHeight: CGFloat? = nil,
            viewportHeight: CGFloat? = nil
        ) {
            if let documentHeight { self.documentHeight = documentHeight }
            if let viewportHeight { self.viewportHeight = viewportHeight }
            guard isVisible else { return }
            offset = SettingsScrollLogic.offsetAfterWheel(
                current: offset,
                deltaY: deltaY,
                documentHeight: self.documentHeight,
                viewportHeight: self.viewportHeight
            )
        }
    }
}
