import CoreGraphics
import Foundation

/// Visual / layout tokens for the native Spotlight shell.
///
/// Collapsed: a single pill capsule. Expanded (results / full): one continuous
/// glass panel containing the search row, a hairline divider and the body.
public enum SpotlightLayout {
    public static let windowInset: CGFloat = 8
    /// Search row height is identical in every mode so the field never jumps.
    public static let capsuleHeight: CGFloat = 56
    /// Kept for source compatibility; always equals `capsuleHeight`.
    public static let capsuleHeightCompact: CGFloat = capsuleHeight
    /// Collapsed pill radius (full pill).
    public static let capsuleCornerRadius: CGFloat = capsuleHeight / 2
    /// Expanded unified panel corner radius.
    public static let expandedCornerRadius: CGFloat = 24
    public static let capsuleHorizontalPadding: CGFloat = 22
    public static let capsuleIconSize: CGFloat = 26
    public static let capsuleIconGap: CGFloat = 10
    /// Kept for source compatibility; body shares the unified panel radius.
    public static let bodyCornerRadius: CGFloat = expandedCornerRadius
    public static let bodyGap: CGFloat = 0
    public static let dividerTopGap: CGFloat = 0
    public static let dividerHeight: CGFloat = 1
    public static let dividerHorizontalInset: CGFloat = 14
    public static let bodyPadding: CGFloat = 8
    public static let tabBarHeight: CGFloat = 32
    public static let tabBarGap: CGFloat = 6
    public static let tabFontSize: CGFloat = 13
    public static let searchFontSize: CGFloat = 20
    public static let panelContentWidth: CGFloat = SpotlightGeometry.panelWidth

    // MARK: - List row alignment grid (tools / automation / chat)

    /// Leading inset shared by tool headers, action rows, automation, and chat.
    public static let listRowHorizontalPadding: CGFloat = 12
    /// Fixed chevron / disclosure column (empty spacer when row has no chevron).
    public static let listChevronColumnWidth: CGFloat = 11
    /// Gap between chevron column and icon column.
    public static let listChevronSpacing: CGFloat = 8
    /// Fixed icon tile size for list rows (tool + action share this).
    public static let listIconColumnWidth: CGFloat = 28
    /// Gap between icon and text stack.
    public static let listIconSpacing: CGFloat = 12
    /// Trailing inset for badges / status / action buttons.
    public static let listTrailingPadding: CGFloat = 16
    /// Title → subtitle / tag spacing inside a list row text stack.
    public static let listTextStackSpacing: CGFloat = 2
    /// Automation / chat action strip reserved width.
    public static let listActionsColumnWidth: CGFloat = 168
    /// Chat session rename+delete strip.
    public static let listChatActionsWidth: CGFloat = 80

    /// Left edge of the icon column (after optional chevron gutter).
    /// When `hasChevron` is true, reserves the disclosure column even if empty
    /// so tool headers and action rows share one text leading edge.
    public static func listIconLeadingInset(hasChevron: Bool) -> CGFloat {
        if hasChevron {
            return listRowHorizontalPadding + listChevronColumnWidth + listChevronSpacing
        }
        return listRowHorizontalPadding
    }

    /// Left edge shared by title, subtitle, and tags.
    public static func listTextLeadingInset(hasChevron: Bool = true, hasIcon: Bool = true) -> CGFloat {
        var x = listIconLeadingInset(hasChevron: hasChevron)
        if hasIcon {
            x += listIconColumnWidth + listIconSpacing
        }
        return x
    }

    /// Group headers: chevron + label on the text grid (no icon column).
    public static func listGroupLabelLeadingInset() -> CGFloat {
        listRowHorizontalPadding + listChevronColumnWidth + 6
    }

    public enum ChromeMode: String, Equatable, Sendable {
        case collapsed
        case results
        case full
    }

    /// Derive chrome from tools mode + active tab.
    public static func chromeMode(tabIsTools: Bool, toolsMode: String) -> ChromeMode {
        if !tabIsTools { return .full }
        switch toolsMode {
        case "collapsed": return .collapsed
        case "searchResults", "results": return .results
        default: return .full
        }
    }

    public static func showsTabs(_ chrome: ChromeMode) -> Bool {
        chrome == .full
    }

    public static func showsBody(_ chrome: ChromeMode) -> Bool {
        chrome != .collapsed
    }

    public static func capsuleHeight(for chrome: ChromeMode) -> CGFloat {
        _ = chrome
        return capsuleHeight
    }

    /// Panel height above the body area (top inset + search row + divider).
    public static func topChromeHeight(for chrome: ChromeMode) -> CGFloat {
        let capsule = capsuleHeight(for: chrome)
        switch chrome {
        case .collapsed:
            return windowInset + capsule + windowInset
        case .results, .full:
            return windowInset + capsule + dividerTopGap + dividerHeight
        }
    }

    /// Extra height reserved inside the body for the tab strip (full mode only).
    public static func bodyTabChrome(for chrome: ChromeMode) -> CGFloat {
        showsTabs(chrome) ? (tabBarHeight + tabBarGap) : 0
    }

    /// Bottom window inset under the unified panel.
    public static func bottomChromeHeight(for chrome: ChromeMode) -> CGFloat {
        chrome == .collapsed ? 0 : windowInset
    }

    /// Pure geometry for the unified panel.
    /// - `surface`: the single glass surface (pill when collapsed, full panel when expanded).
    /// - `capsule`: the search row (identical screen rect in every mode).
    /// - `divider`: hairline under the search row (zero when collapsed).
    /// - `body`: content container frame in panel coordinates (zero when collapsed).
    /// - `tabs`: tab strip in body-local coordinates (full mode only).
    public static func contentFrames(
        in bounds: CGRect,
        chrome: ChromeMode
    ) -> (surface: CGRect, capsule: CGRect, divider: CGRect, tabs: CGRect, body: CGRect) {
        let inset = windowInset
        let innerWidth = max(0, bounds.width - inset * 2)
        let x = bounds.minX + inset
        let capsuleH = capsuleHeight(for: chrome)
        // AppKit y grows upward: the search row sits near the top of the panel.
        let capsuleY = bounds.maxY - inset - capsuleH
        let capsule = CGRect(x: x, y: capsuleY, width: innerWidth, height: capsuleH)

        guard showsBody(chrome) else {
            return (capsule, capsule, .zero, .zero, .zero)
        }

        let surface = CGRect(
            x: x,
            y: bounds.minY + inset,
            width: innerWidth,
            height: max(0, bounds.height - inset * 2)
        )
        let divider = CGRect(
            x: x + dividerHorizontalInset,
            y: capsule.minY - dividerTopGap - dividerHeight,
            width: max(0, innerWidth - dividerHorizontalInset * 2),
            height: dividerHeight
        )
        let bodyBottom = bounds.minY + inset
        let bodyHeight = max(0, divider.minY - bodyBottom)
        let body = CGRect(x: x, y: bodyBottom, width: innerWidth, height: bodyHeight)

        var tabs = CGRect.zero
        if showsTabs(chrome), bodyHeight > bodyPadding * 2 + tabBarHeight {
            tabs = CGRect(
                x: bodyPadding,
                y: bodyHeight - bodyPadding - tabBarHeight,
                width: max(0, innerWidth - bodyPadding * 2),
                height: tabBarHeight
            )
        }
        return (surface, capsule, divider, tabs, body)
    }

    public static func bodyContentFrame(bodyBounds: CGRect, chrome: ChromeMode) -> CGRect {
        let pad = bodyPadding
        guard bodyBounds.width > pad * 2, bodyBounds.height > pad * 2 else {
            return .zero
        }
        var inner = bodyBounds.insetBy(dx: pad, dy: pad)
        if showsTabs(chrome) {
            // Always reserve the tab band, even in a short panel: a conditional
            // reserve let the results view grow over the tab bar and swallow the
            // tab clicks ("工具 tab 点不了了").
            let tabSpace = tabBarHeight + tabBarGap
            inner.size.height = max(0, inner.height - tabSpace)
        }
        return inner
    }

    /// Line height for the 20pt system search font (~23.6pt); matching it keeps
    /// glyphs vertically centered in the 56pt search row.
    public static let searchFieldLineHeight: CGFloat = 24

    public static func searchFieldFrames(in capsuleBounds: CGRect) -> (icon: CGRect, field: CGRect) {
        let pad = capsuleHorizontalPadding
        let iconSide = capsuleIconSize
        let iconX = capsuleBounds.minX + pad
        let iconY = capsuleBounds.midY - iconSide / 2
        let icon = CGRect(x: iconX, y: iconY, width: iconSide, height: iconSide)
        let fieldX = icon.maxX + capsuleIconGap
        let fieldH = searchFieldLineHeight
        let field = CGRect(
            x: fieldX,
            y: capsuleBounds.midY - fieldH / 2,
            width: max(0, capsuleBounds.maxX - pad - fieldX),
            height: fieldH
        )
        return (icon, field)
    }

    /// Pure layout for panel panes.
    public struct PaneLayout: Equatable, Sendable {
        public var surface: CGRect
        public var capsule: CGRect
        public var divider: CGRect
        public var tabs: CGRect
        public var body: CGRect
        public var content: CGRect
        public var searchIcon: CGRect
        public var searchField: CGRect

        public init(
            surface: CGRect,
            capsule: CGRect,
            divider: CGRect,
            tabs: CGRect,
            body: CGRect,
            content: CGRect,
            searchIcon: CGRect,
            searchField: CGRect
        ) {
            self.surface = surface
            self.capsule = capsule
            self.divider = divider
            self.tabs = tabs
            self.body = body
            self.content = content
            self.searchIcon = searchIcon
            self.searchField = searchField
        }
    }

    public static func paneLayout(bounds: CGRect, chrome: ChromeMode) -> PaneLayout {
        let frames = contentFrames(in: bounds, chrome: chrome)
        let search = searchFieldFrames(in: frames.capsule)
        let content = bodyContentFrame(
            bodyBounds: CGRect(origin: .zero, size: frames.body.size),
            chrome: chrome
        )
        return PaneLayout(
            surface: frames.surface,
            capsule: frames.capsule,
            divider: frames.divider,
            tabs: frames.tabs,
            body: frames.body,
            content: content,
            searchIcon: search.icon,
            searchField: search.field
        )
    }
}
