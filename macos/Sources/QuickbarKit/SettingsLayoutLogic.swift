import CoreGraphics
import Foundation

/// Pure layout policy for the Settings window (testable without SwiftUI).
///
/// Given a window or content-area width, returns column count, field widths,
/// and truncation flags so the UI can adapt from the minimum size up to fullscreen.
public enum SettingsLayoutLogic {
    public static let sidebarWidth: CGFloat = 224
    public static let sidebarDividerWidth: CGFloat = 1
    public static let contentPadding: CGFloat = 24
    public static let scrollGutter: CGFloat = 14
    public static let contentMaxWidth: CGFloat = 700

    /// Preferred Settings window minimum (also mirrored by `WindowGeometryStore`).
    public static let windowMinWidth: CGFloat = 820
    public static let windowMinHeight: CGFloat = 560

    /// Below this usable content width, dual-column form rows stack to one column.
    /// Tuned so the preferred minimum window (~820pt) stays single-column.
    public static let dualColumnMinUsableWidth: CGFloat = 560
    /// Below this usable width, long titles/subtitles should truncate with tooltip.
    public static let truncateTitleBelowUsableWidth: CGFloat = 540

    public static let preferredTrailingPickerWidth: CGFloat = 280
    public static let preferredTrailingPickerNarrowWidth: CGFloat = 160
    public static let minTrailingPickerWidth: CGFloat = 120
    public static let preferredSliderWidth: CGFloat = 160
    public static let minSliderWidth: CGFloat = 96

    public enum FormColumns: Int, Equatable, Sendable {
        case one = 1
        case two = 2
    }

    public struct FieldWidthStrategy: Equatable, Sendable {
        public var columns: FormColumns
        public var trailingPickerWidth: CGFloat
        public var trailingPickerNarrowWidth: CGFloat
        public var sliderWidth: CGFloat
        public var truncateTitles: Bool
        public var contentWidth: CGFloat

        public init(
            columns: FormColumns,
            trailingPickerWidth: CGFloat,
            trailingPickerNarrowWidth: CGFloat,
            sliderWidth: CGFloat,
            truncateTitles: Bool,
            contentWidth: CGFloat
        ) {
            self.columns = columns
            self.trailingPickerWidth = trailingPickerWidth
            self.trailingPickerNarrowWidth = trailingPickerNarrowWidth
            self.sliderWidth = sliderWidth
            self.truncateTitles = truncateTitles
            self.contentWidth = contentWidth
        }
    }

    /// Content pane width inside the window (excludes fixed sidebar + divider).
    public static func contentAreaWidth(windowWidth: CGFloat) -> CGFloat {
        max(0, windowWidth - sidebarWidth - sidebarDividerWidth)
    }

    /// Width available to Settings cards after horizontal padding + scroll gutter.
    public static func usableContentWidth(windowWidth: CGFloat) -> CGFloat {
        let area = contentAreaWidth(windowWidth: windowWidth)
        let padded = area - contentPadding - (contentPadding + scrollGutter)
        return max(0, min(padded, contentMaxWidth))
    }

    public static func formColumnCount(usableWidth: CGFloat) -> FormColumns {
        usableWidth >= dualColumnMinUsableWidth ? .two : .one
    }

    public static func shouldTruncateTitles(usableWidth: CGFloat) -> Bool {
        usableWidth < truncateTitleBelowUsableWidth
    }

    public static func trailingPickerWidth(
        usableWidth: CGFloat,
        preferred: CGFloat = preferredTrailingPickerWidth
    ) -> CGFloat {
        // Leave room for icon tile + title + spacing on the leading side.
        let reservedLeading: CGFloat = 160
        let available = max(minTrailingPickerWidth, usableWidth - reservedLeading)
        return min(preferred, available)
    }

    public static func trailingPickerNarrowWidth(usableWidth: CGFloat) -> CGFloat {
        trailingPickerWidth(usableWidth: usableWidth, preferred: preferredTrailingPickerNarrowWidth)
    }

    public static func sliderWidth(usableWidth: CGFloat) -> CGFloat {
        let reservedLeading: CGFloat = 220
        let available = max(minSliderWidth, usableWidth - reservedLeading)
        return min(preferredSliderWidth, available)
    }

    /// Full strategy for a given Settings window width (narrow / medium / wide).
    public static func strategy(windowWidth: CGFloat) -> FieldWidthStrategy {
        let usable = usableContentWidth(windowWidth: windowWidth)
        return FieldWidthStrategy(
            columns: formColumnCount(usableWidth: usable),
            trailingPickerWidth: trailingPickerWidth(usableWidth: usable),
            trailingPickerNarrowWidth: trailingPickerNarrowWidth(usableWidth: usable),
            sliderWidth: sliderWidth(usableWidth: usable),
            truncateTitles: shouldTruncateTitles(usableWidth: usable),
            contentWidth: usable
        )
    }

    /// Convenience: strategy from content-area width (already excluding sidebar).
    public static func strategy(contentAreaWidth: CGFloat) -> FieldWidthStrategy {
        strategy(windowWidth: contentAreaWidth + sidebarWidth + sidebarDividerWidth)
    }
}
