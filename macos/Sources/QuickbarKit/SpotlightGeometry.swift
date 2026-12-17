import Foundation
import CoreGraphics

/// Top-anchored Spotlight panel geometry (matches web panel layout rules).
public enum SpotlightGeometry {
    public static let panelWidth: CGFloat = 680
    public static let collapsedHeight: CGFloat = 72
    public static let minHeight: CGFloat = 64
    public static let maxHeightCap: CGFloat = 900
    public static let topInsetRatio: CGFloat = 0.22

    public struct ScreenFrame: Equatable, Sendable {
        public var visible: CGRect
        public init(visible: CGRect) { self.visible = visible }
    }

    /// Pick screen whose frame contains `point` (AppKit bottom-left coords), else first.
    public static func selectScreen(
        mousePoint: CGPoint,
        screens: [CGRect]
    ) -> CGRect? {
        if let hit = screens.first(where: { $0.contains(mousePoint) }) {
            return hit
        }
        return screens.first
    }

    /// Initial centered frame with top at 22% below visible maxY.
    public static func initialFrame(
        visibleFrame: CGRect,
        height: CGFloat = collapsedHeight
    ) -> CGRect {
        let h = clampHeight(height, visible: visibleFrame)
        let topY = topY(for: visibleFrame)
        let x = visibleFrame.midX - panelWidth / 2
        let frame = CGRect(x: x, y: topY - h, width: panelWidth, height: h)
        return clamp(frame, to: visibleFrame)
    }

    /// Resize keeping the top edge fixed (top-anchored).
    public static func resizeTopAnchored(
        current: CGRect,
        newHeight: CGFloat,
        visibleFrame: CGRect
    ) -> CGRect {
        let top = current.maxY
        let h = clampHeight(newHeight, visible: visibleFrame)
        var frame = CGRect(x: current.origin.x, y: top - h, width: panelWidth, height: h)
        // Keep horizontal position; only clamp into visible.
        frame = clamp(frame, to: visibleFrame)
        // Restore top if clamp moved it (prefer top-anchored within bounds).
        if frame.maxY != top {
            let clampedTop = min(top, visibleFrame.maxY)
            frame.origin.y = clampedTop - frame.height
            frame = clamp(frame, to: visibleFrame)
        }
        return frame
    }

    public static func topY(for visibleFrame: CGRect) -> CGFloat {
        visibleFrame.maxY - visibleFrame.height * topInsetRatio
    }

    public static func clampHeight(_ height: CGFloat, visible: CGRect) -> CGFloat {
        let maxH = min(visible.height * 0.70, maxHeightCap)
        return min(max(height, minHeight), maxH)
    }

    public static func clamp(_ frame: CGRect, to visible: CGRect) -> CGRect {
        var f = frame
        if f.width > visible.width {
            f.size.width = visible.width
        }
        if f.height > visible.height {
            f.size.height = visible.height
        }
        if f.minX < visible.minX {
            f.origin.x = visible.minX
        }
        if f.maxX > visible.maxX {
            f.origin.x = visible.maxX - f.width
        }
        if f.minY < visible.minY {
            f.origin.y = visible.minY
        }
        if f.maxY > visible.maxY {
            f.origin.y = visible.maxY - f.height
        }
        return f
    }

    /// True when two panel heights are close enough that a resize would be a no-op.
    public static func heightsApproximatelyEqual(_ a: CGFloat, _ b: CGFloat, epsilon: CGFloat = 0.5) -> Bool {
        abs(a - b) < epsilon
    }

    /// Ease-in-ease-out curve for height animation (`t` in 0…1).
    public static func easeInEaseOut(_ t: CGFloat) -> CGFloat {
        let x = min(max(t, 0), 1)
        return x * x * (3 - 2 * x)
    }

    /// Interpolate a top-anchored frame between `start.height` and `endHeight`.
    /// Progress should already be eased (0…1). Top edge stays fixed.
    public static func interpolatedFrame(
        from start: CGRect,
        toHeight endHeight: CGFloat,
        progress: CGFloat,
        visibleFrame: CGRect
    ) -> CGRect {
        let t = min(max(progress, 0), 1)
        let height = start.height + (endHeight - start.height) * t
        return resizeTopAnchored(current: start, newHeight: height, visibleFrame: visibleFrame)
    }
}
