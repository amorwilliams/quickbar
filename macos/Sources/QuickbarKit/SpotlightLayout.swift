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
    public static let dividerTopGap: CGFloat = 8
    public static let dividerHeight: CGFloat = 1
    public static let dividerHorizontalInset: CGFloat = 14
    public static let bodyPadding: CGFloat = 8
    public static let tabBarHeight: CGFloat = 32
    public static let tabBarGap: CGFloat = 6
    public static let tabFontSize: CGFloat = 13
    public static let searchFontSize: CGFloat = 20
    public static let panelContentWidth: CGFloat = SpotlightGeometry.panelWidth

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
            let tabSpace = tabBarHeight + tabBarGap
            if inner.height > tabSpace {
                inner.size.height -= tabSpace
            }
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
