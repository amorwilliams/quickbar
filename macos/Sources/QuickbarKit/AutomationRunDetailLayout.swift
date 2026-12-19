import CoreGraphics
import Foundation

/// Geometry for the automation run-detail overlay.
public enum AutomationRunDetailLayout {
    public static let cornerRadius: CGFloat = 10
    public static let maxPanelWidth: CGFloat = 420
    public static let maxPanelHeight: CGFloat = 300
    public static let minPanelHeight: CGFloat = 180
    /// Fetch/display cap so a long history can actually overflow and scroll.
    public static let displayedRunLimit = 30

    public static func panelSize(in bounds: CGSize, padding: CGFloat = 8) -> CGSize {
        let width = min(maxPanelWidth, max(0, bounds.width - padding * 2))
        let height = min(maxPanelHeight, max(minPanelHeight, bounds.height - 40))
        return CGSize(width: width, height: min(height, max(0, bounds.height)))
    }

    public static func panelFrame(in bounds: CGRect, padding: CGFloat = 8) -> CGRect {
        let size = panelSize(in: bounds.size, padding: padding)
        return CGRect(
            x: bounds.minX + (bounds.width - size.width) / 2,
            y: bounds.minY + (bounds.height - size.height) / 2,
            width: size.width,
            height: size.height
        )
    }

    public static func documentHeight(contentHeight: CGFloat, visibleHeight: CGFloat) -> CGFloat {
        max(contentHeight, visibleHeight)
    }

    public static func needsVerticalScroller(contentHeight: CGFloat, visibleHeight: CGFloat) -> Bool {
        contentHeight > visibleHeight + 0.5
    }
}

/// Hit routing while the run-detail overlay is open.
///
/// Points are in the automation tab's own coordinates. Clicks inside the panel
/// go to the panel (including 关闭); every other click is consumed by the tab
/// so it cannot reach a row behind the overlay.
public enum AutomationRunDetailModal {
    public static func clickHitsPanel(panelFrame: CGRect, point: CGPoint) -> Bool {
        panelFrame.contains(point)
    }

    public static func clickOutsidePanelShouldDismiss(panelFrame: CGRect, point: CGPoint) -> Bool {
        !panelFrame.contains(point)
    }
}

/// Escape handling on the automation tab: close the log panel first.
public enum AutomationEscLogic {
    public enum Action: Equatable, Sendable {
        case dismissRunsDetail
        case discardDraft
        case leaveAutomationTab
    }

    public static func automationTabAction(runsDetailOpen: Bool, draftOpen: Bool) -> Action {
        if runsDetailOpen { return .dismissRunsDetail }
        if draftOpen { return .discardDraft }
        return .leaveAutomationTab
    }
}
