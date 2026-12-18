import Foundation

/// How the 模型引擎 Settings page should present probe / refresh state.
public enum EngineProbePresentation: Equatable, Sendable {
    /// Show last-known engines/models; background refresh must not flash loading.
    case showCached
    /// Show「检测中」— explicit refresh, first paint with no data, or last probe failed.
    case detecting
    /// Probe finished with no installed engines.
    case empty
}

/// Cache-first engine Settings presentation helpers (testable, UI-free).
public enum EngineSettingsLogic {
    /// Soft cap for tag / badge labels so long model ids truncate instead of wrapping.
    public static let tagMaxChars = 40

    /// Decide whether the refresh button / empty area should show「检测中」.
    ///
    /// Detecting only when:
    /// - user explicitly refreshed, or
    /// - there is no cached engine snapshot yet, or
    /// - the last probe failed / timed out and we have nothing to show.
    public static func probePresentation(
        hasCachedEngines: Bool,
        installedCount: Int,
        isExplicitRefresh: Bool,
        lastProbeFailed: Bool
    ) -> EngineProbePresentation {
        if isExplicitRefresh {
            return .detecting
        }
        if !hasCachedEngines {
            return .detecting
        }
        if lastProbeFailed && installedCount == 0 {
            return .detecting
        }
        if installedCount == 0 {
            return .empty
        }
        return .showCached
    }

    public static func shouldShowDetecting(
        hasCachedEngines: Bool,
        isExplicitRefresh: Bool,
        lastProbeFailed: Bool
    ) -> Bool {
        probePresentation(
            hasCachedEngines: hasCachedEngines,
            installedCount: hasCachedEngines ? 1 : 0,
            isExplicitRefresh: isExplicitRefresh,
            lastProbeFailed: lastProbeFailed
        ) == .detecting
    }

    /// Silent enter-tab refresh is allowed when we already have something to paint.
    public static func shouldSilentRefreshOnEnter(
        hasCachedEngines: Bool,
        isExplicitRefresh: Bool,
        isAlreadyRefreshing: Bool
    ) -> Bool {
        guard !isExplicitRefresh, !isAlreadyRefreshing else { return false }
        return hasCachedEngines
    }

    /// First enter with no cache should kick a visible probe (not silent).
    public static func shouldVisibleProbeOnEnter(
        hasCachedEngines: Bool,
        isAlreadyRefreshing: Bool
    ) -> Bool {
        !hasCachedEngines && !isAlreadyRefreshing
    }

    /// Apply a new status snapshot only when content actually changed.
    public static func shouldReplaceStatus(
        previous: EnginesStatusView?,
        next: EnginesStatusView
    ) -> Bool {
        previous != next
    }

    /// Merge model maps without wiping keys the daemon omitted (empty cache on status IPC).
    public static func mergeEngineModels(
        existing: [String: [EngineModelView]],
        incoming: [String: [EngineModelView]]
    ) -> [String: [EngineModelView]] {
        guard !incoming.isEmpty else { return existing }
        var merged = existing
        for (engineId, models) in incoming {
            merged[engineId] = models
        }
        return merged
    }

    /// Single-line tag text: trim + hard cap with ellipsis (SwiftUI still gets lineLimit(1)).
    public static func singleLineTag(_ raw: String, maxChars: Int = tagMaxChars) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard maxChars > 0, trimmed.count > maxChars else { return trimmed }
        let end = trimmed.index(trimmed.startIndex, offsetBy: maxChars)
        return String(trimmed[..<end]) + "…"
    }

    /// Tags must never use vertical fixedSize; callers pair with lineLimit(1).
    public static var tagUsesVerticalFixedSize: Bool { false }
}
