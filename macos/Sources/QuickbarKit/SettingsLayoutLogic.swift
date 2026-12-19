import CoreGraphics
import Foundation

/// Pure layout policy for the Settings window (testable without SwiftUI).
///
/// Given a window or content-area width, returns column count, field widths,
/// and truncation flags so the UI can adapt from the minimum size up to fullscreen.
///
/// Also encodes the shared **vertical alignment grid** for settings list rows:
/// fixed icon column, shared text leading edge (title / tags / subtitle),
/// uniform text-stack spacing, and a reserved trailing control column.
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

    // MARK: - Row alignment grid

    /// Card-internal horizontal inset for every settings list row.
    public static let rowHorizontalPadding: CGFloat = 14
    /// Fixed width for the leading icon / glyph column (tiles and SF Symbols share this).
    public static let iconColumnWidth: CGFloat = 28
    /// Gap between the icon column and the text column.
    public static let iconSpacing: CGFloat = 12
    /// Uniform spacing between title, tag row, and subtitle inside a row.
    public static let textStackSpacing: CGFloat = 2
    /// Vertical padding above/below row content.
    public static let rowVerticalPadding: CGFloat = 8
    /// Minimum row height for single-line title + trailing control.
    public static let rowMinHeight: CGFloat = 48
    /// Nominal height of one title line (13pt medium).
    public static let titleLineHeight: CGFloat = 18
    /// Nominal height of one subtitle / detail line (11pt).
    public static let subtitleLineHeight: CGFloat = 14
    /// Nominal height of a single tag chip row.
    public static let tagRowHeight: CGFloat = 20
    /// Horizontal gap between chips in a tag flow.
    public static let tagRowSpacing: CGFloat = 4
    /// Spacing between SettingsSection cards.
    public static let sectionSpacing: CGFloat = 14
    /// Section title inset — matches card row padding so titles sit on the icon grid line.
    public static let sectionTitleHorizontalPadding: CGFloat = 14
    /// Minimum width reserved for a trailing switch / button cluster.
    public static let trailingControlMinWidth: CGFloat = 52
    /// Extra width for the 「⋯」 more control beside a switch.
    public static let trailingMoreButtonWidth: CGFloat = 28
    /// Gap between switch and more button.
    public static let trailingControlSpacing: CGFloat = 6
    /// Reserved width for a two-button trailing cluster (编辑 / 删除, 打开 / 选择…).
    public static let trailingButtonClusterWidth: CGFloat = 148
    /// Reserved width for a three-button trailing cluster (path rows with open+pick+clear).
    public static let trailingButtonClusterWideWidth: CGFloat = 210
    /// Slider + percent label trailing cluster.
    public static let trailingSliderClusterWidth: CGFloat = 210

    /// Form label column (Agent / Engine expanded forms). Right-aligned for a neat value grid.
    public static let formLabelWidth: CGFloat = 80
    public static let formLabelSpacing: CGFloat = 10
    public static let formLabelAlignment: FormLabelAlignment = .trailing
    public static let formRowSpacing: CGFloat = 7
    public static let formGroupSpacing: CGFloat = 10

    public enum FormColumns: Int, Equatable, Sendable {
        case one = 1
        case two = 2
    }

    public enum FormLabelAlignment: String, Equatable, Sendable {
        /// Labels flush-right against the value column (chosen grid).
        case trailing
        case leading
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

    /// Kind of trailing control column — drives reserved width so text/tags
    /// never run under pickers and right edges share one rail.
    public enum TrailingKind: Equatable, Sendable {
        case none
        /// Single switch / status / small control (≥52).
        case control
        /// Switch + ⋯ more.
        case controlMore
        /// Full trailing picker (theme / default model).
        case picker
        /// Narrow trailing picker (effort / agent).
        case pickerNarrow
        /// Model + effort pickers side by side (one right-aligned cluster).
        case pickerPair
        /// Slider + percent label.
        case sliderCluster
        /// Two bordered buttons (编辑/删除).
        case buttonCluster
        /// Three bordered buttons (打开/选择/清除).
        case buttonClusterWide
        /// Explicit width (e.g. permission picker +40).
        case custom(CGFloat)
    }

    /// Flags describing what a settings list row contains.
    public struct RowContent: Equatable, Sendable {
        public var hasIcon: Bool
        public var hasTags: Bool
        public var hasSubtitle: Bool
        public var hasTrailing: Bool
        /// When true, trailing includes switch + more (⋯); otherwise a single control.
        public var hasTrailingMore: Bool
        /// Preferred trailing column role (overrides hasTrailing / hasTrailingMore when set).
        public var trailingKind: TrailingKind?

        public init(
            hasIcon: Bool = true,
            hasTags: Bool = false,
            hasSubtitle: Bool = false,
            hasTrailing: Bool = true,
            hasTrailingMore: Bool = false,
            trailingKind: TrailingKind? = nil
        ) {
            self.hasIcon = hasIcon
            self.hasTags = hasTags
            self.hasSubtitle = hasSubtitle
            self.hasTrailing = hasTrailing
            self.hasTrailingMore = hasTrailingMore
            self.trailingKind = trailingKind
        }
    }

    /// Measured layout constants for one settings list row.
    public struct RowMetrics: Equatable, Sendable {
        public var horizontalPadding: CGFloat
        public var iconColumnWidth: CGFloat
        public var iconSpacing: CGFloat
        /// Left edge of title / tags / subtitle (same vertical grid line).
        public var textLeadingInset: CGFloat
        public var textStackSpacing: CGFloat
        public var verticalPadding: CGFloat
        public var minHeight: CGFloat
        /// Reserved trailing column width so tags wrap instead of shoving controls.
        public var trailingColumnWidth: CGFloat
        /// Divider starts under the text column (matches title leading when icon present).
        public var dividerLeadingInset: CGFloat
        /// How the leading icon aligns relative to the text stack.
        public var iconVerticalAlignment: IconVerticalAlignment
        /// Top padding when the icon/text HStack is top-aligned (0 for center alignment).
        public var iconContentCenterOffset: CGFloat
        /// Icon center Y within the text stack when vertically centered in content.
        public var iconCenterYInContent: CGFloat
        public var isSingleLine: Bool

        public init(
            horizontalPadding: CGFloat,
            iconColumnWidth: CGFloat,
            iconSpacing: CGFloat,
            textLeadingInset: CGFloat,
            textStackSpacing: CGFloat,
            verticalPadding: CGFloat,
            minHeight: CGFloat,
            trailingColumnWidth: CGFloat,
            dividerLeadingInset: CGFloat,
            iconVerticalAlignment: IconVerticalAlignment,
            iconContentCenterOffset: CGFloat,
            iconCenterYInContent: CGFloat,
            isSingleLine: Bool
        ) {
            self.horizontalPadding = horizontalPadding
            self.iconColumnWidth = iconColumnWidth
            self.iconSpacing = iconSpacing
            self.textLeadingInset = textLeadingInset
            self.textStackSpacing = textStackSpacing
            self.verticalPadding = verticalPadding
            self.minHeight = minHeight
            self.trailingColumnWidth = trailingColumnWidth
            self.dividerLeadingInset = dividerLeadingInset
            self.iconVerticalAlignment = iconVerticalAlignment
            self.iconContentCenterOffset = iconContentCenterOffset
            self.iconCenterYInContent = iconCenterYInContent
            self.isSingleLine = isSingleLine
        }

        /// Compatibility alias — always 0 under `centerInContent` (HStack.center).
        public var iconTitleCenterOffset: CGFloat { iconContentCenterOffset }
    }

    /// Vertical placement of the leading icon relative to the text column.
    public enum IconVerticalAlignment: String, Equatable, Sendable {
        /// Icon center matches the full text stack (title ± tags ± subtitle).
        case centerInContent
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

    /// Gap between the model and effort pickers in a `.pickerPair` cluster.
    public static let pairPickerSpacing: CGFloat = 6
    /// Reserved width of the reasoning-effort slot in a model+effort pair.
    /// Single trailing controls share the pair's right rail; they do not inset
    /// by this slot — they sit on the same trailing edge as the effort picker.
    public static let effortPickerSlotWidth: CGFloat = 96

    /// Shared trailing rail width for picker clusters at a live usable width.
    /// Equals the `.pickerPair` reservation so model+effort rows keep their
    /// reserved column while every trailing control still right-aligns.
    public static func sharedTrailingRailWidth(usableWidth: CGFloat) -> CGFloat {
        trailingColumnWidth(.pickerPair, usableWidth: usableWidth)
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

    // MARK: - Row metrics

    /// Left edge shared by title, tag row, and subtitle.
    public static func textLeadingInset(hasIcon: Bool) -> CGFloat {
        if hasIcon {
            return rowHorizontalPadding + iconColumnWidth + iconSpacing
        }
        return rowHorizontalPadding
    }

    /// Divider inset matching the text column leading edge.
    public static func dividerLeadingInset(hasIcon: Bool) -> CGFloat {
        textLeadingInset(hasIcon: hasIcon)
    }

    /// Width reserved for trailing controls so the text/tag column wraps first.
    public static func trailingColumnWidth(hasTrailing: Bool, hasTrailingMore: Bool) -> CGFloat {
        guard hasTrailing else { return 0 }
        if hasTrailingMore {
            return trailingControlMinWidth + trailingControlSpacing + trailingMoreButtonWidth
        }
        return trailingControlMinWidth
    }

    /// Resolve reserved trailing width from an explicit kind (window-aware for pickers).
    public static func trailingColumnWidth(
        _ kind: TrailingKind,
        usableWidth: CGFloat? = nil
    ) -> CGFloat {
        switch kind {
        case .none:
            return 0
        case .control:
            return trailingControlMinWidth
        case .controlMore:
            return trailingControlMinWidth + trailingControlSpacing + trailingMoreButtonWidth
        case .picker:
            if let usableWidth {
                return trailingPickerWidth(usableWidth: usableWidth)
            }
            return preferredTrailingPickerWidth
        case .pickerNarrow:
            if let usableWidth {
                return trailingPickerNarrowWidth(usableWidth: usableWidth)
            }
            return preferredTrailingPickerNarrowWidth
        case .pickerPair:
            let base = usableWidth.map { trailingPickerWidth(usableWidth: $0) }
                ?? preferredTrailingPickerWidth
            let narrow = usableWidth.map { trailingPickerNarrowWidth(usableWidth: $0) }
                ?? preferredTrailingPickerNarrowWidth
            return base + pairPickerSpacing + narrow
        case .sliderCluster:
            return trailingSliderClusterWidth
        case .buttonCluster:
            return trailingButtonClusterWidth
        case .buttonClusterWide:
            return trailingButtonClusterWideWidth
        case .custom(let width):
            return max(0, width)
        }
    }

    /// Map legacy flags + optional kind onto a concrete TrailingKind.
    public static func resolvedTrailingKind(_ content: RowContent) -> TrailingKind {
        if let kind = content.trailingKind {
            return kind
        }
        if !content.hasTrailing { return .none }
        return content.hasTrailingMore ? .controlMore : .control
    }

    /// Content height of the text stack (title ± tags ± subtitle) before vertical padding.
    public static func textStackHeight(hasTags: Bool, hasSubtitle: Bool) -> CGFloat {
        var height = titleLineHeight
        if hasTags {
            height += textStackSpacing + tagRowHeight
        }
        if hasSubtitle {
            height += textStackSpacing + subtitleLineHeight
        }
        return height
    }

    /// Icons always center in the full text stack (single-line or title+tags+subtitle).
    public static func iconVerticalAlignment(for content: RowContent) -> IconVerticalAlignment {
        _ = content
        return .centerInContent
    }

    /// Center Y of the icon within the text stack when using `centerInContent`.
    public static func iconCenterYInContent(
        hasTags: Bool,
        hasSubtitle: Bool,
        iconHeight: CGFloat = iconColumnWidth
    ) -> CGFloat {
        _ = iconHeight
        return textStackHeight(hasTags: hasTags, hasSubtitle: hasSubtitle) / 2
    }

    /// Top padding only needed for a top-aligned HStack. Center alignment uses 0.
    public static func iconContentCenterOffset(
        content: RowContent,
        iconHeight: CGFloat = iconColumnWidth
    ) -> CGFloat {
        switch iconVerticalAlignment(for: content) {
        case .centerInContent:
            return 0
        }
    }

    /// Legacy name kept for call sites; prefer `iconContentCenterOffset`.
    public static func iconTitleCenterOffset(iconHeight: CGFloat = iconColumnWidth) -> CGFloat {
        // Previously centered on the title band; that pinned icons to the top of
        // multi-line rows. Center-in-content uses HStack.center → offset 0.
        _ = iconHeight
        return 0
    }

    /// Leading inset for controls indented under a form label column.
    public static func formControlLeadingInset(
        labelWidth: CGFloat = formLabelWidth,
        spacing: CGFloat = formLabelSpacing
    ) -> CGFloat {
        labelWidth + spacing
    }

    /// Expanded agent/engine forms stay on a **single** label→value grid.
    /// Pairing two `formField`s into dual columns shifts the secondary label
    /// off that vertical edge (e.g. 「推理强度」 beside 「模型」).
    public static let formUsesSingleColumnGrid: Bool = true

    /// Whether an expanded settings form should stack fields instead of
    /// placing two labeled controls side-by-side.
    public static func formStacksLabeledFields(
        windowColumns: FormColumns
    ) -> Bool {
        _ = windowColumns
        return formUsesSingleColumnGrid
    }

    /// Cap reserved trailing so the text column keeps at least `minTextColumnWidth`.
    public static func clampedTrailingColumnWidth(
        requested: CGFloat,
        hasIcon: Bool,
        usableWidth: CGFloat?,
        minTextColumnWidth: CGFloat = 96
    ) -> CGFloat {
        guard requested > 0 else { return 0 }
        guard let usableWidth, usableWidth > 0 else { return requested }
        let leading = rowHorizontalPadding * 2
            + (hasIcon ? iconColumnWidth + iconSpacing : 0)
            + iconSpacing // gap before trailing rail
        let maxTrailing = max(trailingControlMinWidth, usableWidth - leading - minTextColumnWidth)
        return min(requested, maxTrailing)
    }

    /// Row metrics for the given content flags.
    /// Pass `usableWidth` so picker / narrow-picker rows reserve the live trailing width.
    public static func rowMetrics(
        _ content: RowContent,
        usableWidth: CGFloat? = nil
    ) -> RowMetrics {
        let hasMultiLine = content.hasTags || content.hasSubtitle
        let stackHeight = textStackHeight(hasTags: content.hasTags, hasSubtitle: content.hasSubtitle)
        let minHeight = max(rowMinHeight, stackHeight + rowVerticalPadding * 2)
        let kind = resolvedTrailingKind(content)
        let requested = trailingColumnWidth(kind, usableWidth: usableWidth)
        let trailing = clampedTrailingColumnWidth(
            requested: requested,
            hasIcon: content.hasIcon,
            usableWidth: usableWidth
        )
        let textLeading = textLeadingInset(hasIcon: content.hasIcon)
        let iconAlign = iconVerticalAlignment(for: content)
        let iconOffset = content.hasIcon ? iconContentCenterOffset(content: content) : 0
        let iconCenterY = content.hasIcon
            ? iconCenterYInContent(hasTags: content.hasTags, hasSubtitle: content.hasSubtitle)
            : 0
        return RowMetrics(
            horizontalPadding: rowHorizontalPadding,
            iconColumnWidth: content.hasIcon ? iconColumnWidth : 0,
            iconSpacing: content.hasIcon ? iconSpacing : 0,
            textLeadingInset: textLeading,
            textStackSpacing: textStackSpacing,
            verticalPadding: rowVerticalPadding,
            minHeight: minHeight,
            trailingColumnWidth: trailing,
            dividerLeadingInset: dividerLeadingInset(hasIcon: content.hasIcon),
            iconVerticalAlignment: iconAlign,
            iconContentCenterOffset: iconOffset,
            iconCenterYInContent: iconCenterY,
            isSingleLine: !hasMultiLine
        )
    }

    /// Whether a trailing picker of `pickerWidth` fits beside the text column at `usableWidth`
    /// without overlapping tags (text column keeps at least `minTextColumnWidth`).
    public static func trailingFits(
        usableWidth: CGFloat,
        pickerWidth: CGFloat,
        content: RowContent = RowContent(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true),
        minTextColumnWidth: CGFloat = 120
    ) -> Bool {
        let metrics = rowMetrics(content)
        let reserved = metrics.horizontalPadding * 2
            + metrics.iconColumnWidth
            + metrics.iconSpacing
            + max(metrics.trailingColumnWidth, pickerWidth)
        return usableWidth - reserved >= minTextColumnWidth
    }
}
