import CoreGraphics
import Foundation

/// Pure show/reveal rules for the Spotlight panel (testable without AppKit).
///
/// First paint must already be the settled height — never a stale tools-list
/// height that then shrinks, and never a bare capsule: opening Quickbar shows the
/// tool list so the tab bar and rows are there from the first frame.
public enum SpotlightPanelLogic {
    /// Tools chrome mode for a fresh show given the search field contents.
    public static func toolsModeForShow(queryIsEmpty: Bool) -> String {
        queryIsEmpty ? "full" : "results"
    }

    /// The tool list is always painted (empty query shows every tool).
    public static func shouldPaintToolsResultsList(queryIsEmpty: Bool) -> Bool {
        _ = queryIsEmpty
        return true
    }

    /// Empty query keeps the full list; a stored expanded mode is respected as-is.
    public static func effectiveToolsModeForPaint(queryIsEmpty: Bool, storedMode: String) -> String {
        if queryIsEmpty { return "full" }
        switch storedMode {
        case "collapsed", "results", "searchResults", "full", "allTools":
            return storedMode == "searchResults" ? "results"
                : storedMode == "allTools" ? "full"
                : storedMode
        default:
            return "results"
        }
    }

    /// Settled tools-tab height for show/reveal. Empty query → full list; else results height.
    public static func toolsShowHeight(
        queryIsEmpty: Bool,
        resultRowCount: Int,
        visibleHeight: CGFloat
    ) -> CGFloat {
        let mode = toolsModeForShow(queryIsEmpty: queryIsEmpty)
        if queryIsEmpty {
            return SpotlightHeight.toolsHeight(
                mode: mode,
                rowCount: max(resultRowCount, 0),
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
}
