import CoreGraphics
import Foundation

/// Generation-tracked debounce helper for history / suggest queries.
public final class DebouncedSearch: @unchecked Sendable {
    private let queue = DispatchQueue(label: "com.quickbar.debounced-search")
    private var workItem: DispatchWorkItem?
    public private(set) var generation: UInt64 = 0

    public init() {}

    /// Cancel pending work and bump generation. Returns the new generation.
    @discardableResult
    public func cancel() -> UInt64 {
        queue.sync {
            workItem?.cancel()
            workItem = nil
            generation &+= 1
            return generation
        }
    }

    /// Schedule `block` after `delay`. Returns the generation for this schedule.
    @discardableResult
    public func schedule(delay: TimeInterval, block: @escaping (_ generation: UInt64) -> Void) -> UInt64 {
        queue.sync {
            workItem?.cancel()
            generation &+= 1
            let gen = generation
            let item = DispatchWorkItem {
                block(gen)
            }
            workItem = item
            queue.asyncAfter(deadline: .now() + delay, execute: item)
            return gen
        }
    }

    public func isCurrent(_ gen: UInt64) -> Bool {
        queue.sync { generation == gen }
    }
}

/// Content-fit height for list UIs (history / create chat), capped at 70% of screen.
public enum ContentFitHeight {
    public static func listHeight(
        rowCount: Int,
        rowHeight: CGFloat,
        spacing: CGFloat = 0,
        chrome: CGFloat,
        visibleHeight: CGFloat,
        emptyChrome: CGFloat = 64
    ) -> CGFloat {
        if rowCount <= 0 {
            return chrome + emptyChrome
        }
        let list = CGFloat(rowCount) * (rowHeight + spacing)
        let desired = chrome + list
        let maxH = min(visibleHeight * 0.70, SpotlightGeometry.maxHeightCap)
        return min(desired, maxH)
    }

    /// Whether the list should scroll (desired content exceeds max height).
    public static func needsScroll(
        rowCount: Int,
        rowHeight: CGFloat,
        spacing: CGFloat = 0,
        chrome: CGFloat,
        visibleHeight: CGFloat
    ) -> Bool {
        let list = CGFloat(max(rowCount, 0)) * (rowHeight + spacing)
        let desired = chrome + list
        let maxH = min(visibleHeight * 0.70, SpotlightGeometry.maxHeightCap)
        return desired > maxH
    }
}
