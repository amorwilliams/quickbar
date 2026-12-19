import Foundation

/// Filter / count / color mapping for automation run history.
public enum AutomationRunHistoryLogic {
    public enum Filter: String, CaseIterable, Equatable, Sendable {
        case all
        case succeeded
        case failed
        case cancelled
        case running
        case needsConfirmation
        case skipped

        public var title: String {
            switch self {
            case .all: return "全部"
            case .succeeded: return "成功"
            case .failed: return "失败"
            case .cancelled: return "已取消"
            case .running: return "运行中"
            case .needsConfirmation: return "待确认"
            case .skipped: return "跳过"
            }
        }
    }

    /// Presentation tint. Cancelled is gray (`muted`), distinct from failed red.
    public enum ColorRole: String, Equatable, Sendable {
        case success
        case failure
        case warning
        case accent
        case muted
    }

    public static func colorRole(for status: String) -> ColorRole {
        colorRole(for: AutomationRunStatusKind.from(status: status))
    }

    public static func colorRole(for kind: AutomationRunStatusKind) -> ColorRole {
        switch kind {
        case .succeeded: return .success
        case .failed: return .failure
        case .needsConfirmation: return .warning
        case .running, .queued: return .accent
        case .cancelled, .skipped, .unknown: return .muted
        }
    }

    /// Error / reason line: cancelled copy stays gray, failures stay red.
    public static func errorColorRole(for status: String) -> ColorRole {
        let kind = AutomationRunStatusKind.from(status: status)
        if kind == .cancelled { return .muted }
        if kind == .failed { return .failure }
        return colorRole(for: kind)
    }

    /// Extra error line under a run. Cancelled never prints `error` (the status
    /// label is already 「已取消」). Other statuses omit blank text and text that
    /// only repeats the status label after trimming.
    public static func detailErrorLine(status: String, error: String?) -> String? {
        let kind = AutomationRunStatusKind.from(status: status)
        if kind == .cancelled { return nil }
        let trimmed = error?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        guard !trimmed.isEmpty else { return nil }
        if trimmed == kind.label { return nil }
        return trimmed
    }

    /// Status label plus optional error line, used by run-detail rendering tests.
    public static func detailStatusBlock(status: String, error: String?) -> String {
        let label = AutomationRunStatusKind.from(status: status).label
        if let err = detailErrorLine(status: status, error: error) {
            return "\(label)\n\(err)"
        }
        return label
    }

    public static func matches(_ run: AutomationRunView, filter: Filter) -> Bool {
        let kind = AutomationRunStatusKind.from(status: run.status)
        switch filter {
        case .all:
            return true
        case .succeeded:
            return kind == .succeeded
        case .failed:
            return kind == .failed
        case .cancelled:
            return kind == .cancelled
        case .running:
            return kind == .running || kind == .queued
        case .needsConfirmation:
            return kind == .needsConfirmation
        case .skipped:
            return kind == .skipped
        }
    }

    public static func apply(_ runs: [AutomationRunView], filter: Filter) -> [AutomationRunView] {
        runs.filter { matches($0, filter: filter) }
    }

    public static func counts(in runs: [AutomationRunView]) -> [Filter: Int] {
        var map: [Filter: Int] = [:]
        for filter in Filter.allCases {
            map[filter] = apply(runs, filter: filter).count
        }
        return map
    }

    public static func countCopy(runs: [AutomationRunView], filter: Filter) -> String {
        let counts = counts(in: runs)
        let shown = counts[filter] ?? 0
        let cancelled = counts[.cancelled] ?? 0
        let failed = counts[.failed] ?? 0
        if filter == .all {
            return "\(shown) 次 · 失败 \(failed) · 已取消 \(cancelled)"
        }
        return "\(shown) 次"
    }
}
