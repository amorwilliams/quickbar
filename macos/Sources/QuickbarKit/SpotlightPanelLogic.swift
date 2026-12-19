import CoreGraphics
import Foundation

/// Pure show/reveal rules for the Spotlight panel (testable without AppKit).
///
/// First paint must already be the settled empty/collapsed or results height —
/// never a stale tools-list height that then shrinks after data/mode catches up.
public enum SpotlightPanelLogic {
    /// Tools chrome mode for a fresh show given the search field contents.
    public static func toolsModeForShow(queryIsEmpty: Bool) -> String {
        queryIsEmpty ? "collapsed" : "results"
    }

    /// The tool list is painted whenever the mode asks for it — including an
    /// empty query after ⌘1 expands the list.
    public static func shouldPaintToolsResultsList(queryIsEmpty: Bool) -> Bool {
        _ = queryIsEmpty
        return true
    }

    /// The stored mode is the truth.
    ///
    /// Forcing `collapsed` whenever the query was empty also blocked ⌘1 from
    /// expanding an empty tools tab, so the shortcut looked dead. Stale modes are
    /// cleared by `resetToolsSessionForShow()` on every show instead.
    public static func effectiveToolsModeForPaint(queryIsEmpty: Bool, storedMode: String) -> String {
        _ = queryIsEmpty
        switch storedMode {
        case "collapsed", "results", "searchResults", "full", "allTools":
            return storedMode == "searchResults" ? "results"
                : storedMode == "allTools" ? "full"
                : storedMode
        default:
            return "results"
        }
    }

    /// Settled tools-tab height for show/reveal. Empty query → capsule; else results height.
    public static func toolsShowHeight(
        queryIsEmpty: Bool,
        resultRowCount: Int,
        visibleHeight: CGFloat
    ) -> CGFloat {
        let mode = toolsModeForShow(queryIsEmpty: queryIsEmpty)
        if queryIsEmpty {
            return SpotlightHeight.toolsHeight(
                mode: "collapsed",
                rowCount: 0,
                visibleHeight: visibleHeight
            )
        }
        return SpotlightHeight.toolsHeight(
            mode: mode,
            rowCount: max(resultRowCount, 0),
            visibleHeight: visibleHeight
        )
    }

    /// Height applied on the reveal frame (must match `settledHeight` for the same inputs).
    public static func firstShowHeight(
        queryIsEmpty: Bool,
        resultRowCount: Int,
        visibleHeight: CGFloat
    ) -> CGFloat {
        toolsShowHeight(
            queryIsEmpty: queryIsEmpty,
            resultRowCount: resultRowCount,
            visibleHeight: visibleHeight
        )
    }

    /// Height after tools/search state is ready (same pure function as first show).
    public static func settledHeight(
        queryIsEmpty: Bool,
        resultRowCount: Int,
        visibleHeight: CGFloat
    ) -> CGFloat {
        toolsShowHeight(
            queryIsEmpty: queryIsEmpty,
            resultRowCount: resultRowCount,
            visibleHeight: visibleHeight
        )
    }

    /// Reveal frame snaps to the settled size; later user-driven resizes may animate.
    public static func shouldAnimateHeightDuringReveal(_ revealing: Bool) -> Bool {
        !revealing
    }

    /// `prepareForShow` only resets model state. The controller paints once after the
    /// settled frame is applied, so show does not layout the tree twice.
    public static let paintsDuringPrepareForShow = false

    /// `show()` makes the panel key immediately so the next keystroke is not lost.
    public static let makesKeyDuringShow = true

    /// App activation and search-field IME focus wait until the first visible frame.
    public static let activatesAppAndFocusAfterFirstFrame = true
}

/// Skip redundant search-field chrome writes. Rewriting `placeholderAttributedString`
/// while the field is first responder restarts the field editor and waits on IME XPC.
public enum SearchFieldChromeLogic {
    public static func shouldApplyPlaceholder(
        currentPlaceholder: String,
        nextPlaceholder: String
    ) -> Bool {
        currentPlaceholder != nextPlaceholder
    }

    public static func shouldRefreshChrome(
        appliedPlaceholder: String?,
        placeholder: String,
        appliedAppearance: String?,
        appearance: String,
        force: Bool
    ) -> Bool {
        if force { return true }
        return appliedPlaceholder != placeholder || appliedAppearance != appearance
    }
}
