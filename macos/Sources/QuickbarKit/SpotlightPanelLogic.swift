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

    /// Empty query must not paint a results/tools list (stale `full` mode included).
    public static func shouldPaintToolsResultsList(queryIsEmpty: Bool) -> Bool {
        !queryIsEmpty
    }

    /// If the query is empty, ignore any leftover expanded mode from a prior session.
    public static func effectiveToolsModeForPaint(queryIsEmpty: Bool, storedMode: String) -> String {
        if queryIsEmpty { return "collapsed" }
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
}
