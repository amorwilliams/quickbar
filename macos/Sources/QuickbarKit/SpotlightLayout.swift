import CoreGraphics
import Foundation

/// Visual / layout tokens for the native Spotlight shell (capsule + body, no full-bleed chrome).
public enum SpotlightLayout {
    public static let windowInset: CGFloat = 8
    /// Capsule height is identical in collapsed / results / full so the search
    /// field never jumps when chrome mode or panel height changes.
    public static let capsuleHeight: CGFloat = 56
    /// Kept for source compatibility; always equals `capsuleHeight`.
    public static let capsuleHeightCompact: CGFloat = capsuleHeight
    public static let capsuleCornerRadius: CGFloat = capsuleHeight / 2
    public static let capsuleHorizontalPadding: CGFloat = 22
    public static let capsuleIconSize: CGFloat = 16
    public static let capsuleIconGap: CGFloat = 10
    public static let bodyCornerRadius: CGFloat = 16
    public static let bodyGap: CGFloat = 8
    public static let bodyPadding: CGFloat = 11
    public static let tabBarHeight: CGFloat = 32
    public static let tabBarGap: CGFloat = 6
    public static let tabFontSize: CGFloat = 13
    public static let searchFontSize: CGFloat = 17
    public static let panelContentWidth: CGFloat = SpotlightGeometry.panelWidth

    public enum ChromeMode: String, Equatable, Sendable {
        case collapsed
        case results
        case full
    }

    /// Derive chrome from tools mode + active tab (matches former Svelte shellMode).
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

    /// Top chrome above the scrollable body content (insets + capsule + gap).
    /// Full-mode tabs live *inside* the body card (matching legacy Svelte).
    public static func topChromeHeight(for chrome: ChromeMode) -> CGFloat {
        let capsule = capsuleHeight(for: chrome)
        switch chrome {
        case .collapsed:
            return windowInset + capsule + windowInset
        case .results, .full:
            return windowInset + capsule + bodyGap
        }
    }

    /// Extra height reserved inside the body card for the tab strip (full mode only).
    public static func bodyTabChrome(for chrome: ChromeMode) -> CGFloat {
        showsTabs(chrome) ? (tabBarHeight + tabBarGap) : 0
    }

    /// Bottom window inset under the body card.
    public static func bottomChromeHeight(for chrome: ChromeMode) -> CGFloat {
        chrome == .collapsed ? 0 : windowInset
    }

    public static func contentFrames(
        in bounds: CGRect,
        chrome: ChromeMode
    ) -> (capsule: CGRect, tabs: CGRect, body: CGRect) {
        let inset = windowInset
        let innerWidth = max(0, bounds.width - inset * 2)
        let x = bounds.minX + inset
        let capsuleH = capsuleHeight(for: chrome)
        // AppKit y grows upward: capsule sits near the top of the panel.
        let capsuleY = bounds.maxY - inset - capsuleH
        let capsule = CGRect(x: x, y: capsuleY, width: innerWidth, height: capsuleH)

        let bodyTop = capsule.minY - bodyGap
        let bodyBottom = bounds.minY + inset
        let bodyHeight = showsBody(chrome) ? max(0, bodyTop - bodyBottom) : 0
        let body = CGRect(x: x, y: bodyBottom, width: innerWidth, height: bodyHeight)

        // Tabs are laid out in body-local coordinates by the panel controller.
        var tabs = CGRect.zero
        if showsTabs(chrome), bodyHeight > bodyPadding * 2 + tabBarHeight {
            tabs = CGRect(
                x: bodyPadding,
                y: bodyHeight - bodyPadding - tabBarHeight,
                width: max(0, innerWidth - bodyPadding * 2),
                height: tabBarHeight
            )
        }
        return (capsule, tabs, body)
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

    /// Frame height for the text field inside the capsule. NSTextField draws text
    /// from the top of its frame, so match the 17pt system font line height
    /// (~20.02pt) exactly; the centered frame then puts glyphs on the capsule's
    /// vertical center.
    public static let searchFieldLineHeight: CGFloat = 20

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

    /// Pure layout for panel panes (capsule / tabs / body / scroll content).
    public struct PaneLayout: Equatable, Sendable {
        public var capsule: CGRect
        public var tabs: CGRect
        public var body: CGRect
        public var content: CGRect
        public var searchIcon: CGRect
        public var searchField: CGRect

        public init(
            capsule: CGRect,
            tabs: CGRect,
            body: CGRect,
            content: CGRect,
            searchIcon: CGRect,
            searchField: CGRect
        ) {
            self.capsule = capsule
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
            capsule: frames.capsule,
            tabs: frames.tabs,
            body: frames.body,
            content: content,
            searchIcon: search.icon,
            searchField: search.field
        )
    }
}
