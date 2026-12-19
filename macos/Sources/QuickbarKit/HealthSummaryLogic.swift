import Foundation

/// Engine status painted as a Settings health dot.
public enum HealthEngineDot: String, Equatable, Sendable {
    case running
    case stopped
    case unknown

    public var glyph: String {
        switch self {
        case .running, .stopped: return "●"
        case .unknown: return "?"
        }
    }

    public var label: String {
        switch self {
        case .running: return "运行中"
        case .stopped: return "已停止"
        case .unknown: return "未知"
        }
    }
}

/// One formatted table-row count on the 维护 → 运行状态 card.
public struct HealthRowCountLine: Equatable, Sendable {
    public var table: String
    public var label: String
    public var countText: String

    public init(table: String, label: String, countText: String) {
        self.table = table
        self.label = label
        self.countText = countText
    }
}

/// Formatted 运行状态 snapshot for Settings and tests.
public struct HealthSummaryDisplay: Equatable, Sendable {
    public var daemonVersion: String
    public var daemonPid: String
    public var daemonUptime: String
    public var dbSchema: String
    public var dbSize: String
    public var rowCounts: [HealthRowCountLine]
    public var automationEnabled: String
    public var needsConfirmation: Int
    public var needsConfirmationText: String
    public var needsConfirmationHighlighted: Bool
    public var expiredPending: String
    public var lastRunAt: String
    public var splashDot: HealthEngineDot
    public var ollamaDot: HealthEngineDot
    public var panelOpenLatency: String
    public var problems: [String]
    public var showProblemsBanner: Bool

    public init(
        daemonVersion: String,
        daemonPid: String,
        daemonUptime: String,
        dbSchema: String,
        dbSize: String,
        rowCounts: [HealthRowCountLine],
        automationEnabled: String,
        needsConfirmation: Int,
        needsConfirmationText: String,
        needsConfirmationHighlighted: Bool,
        expiredPending: String,
        lastRunAt: String,
        splashDot: HealthEngineDot,
        ollamaDot: HealthEngineDot,
        panelOpenLatency: String,
        problems: [String],
        showProblemsBanner: Bool
    ) {
        self.daemonVersion = daemonVersion
        self.daemonPid = daemonPid
        self.daemonUptime = daemonUptime
        self.dbSchema = dbSchema
        self.dbSize = dbSize
        self.rowCounts = rowCounts
        self.automationEnabled = automationEnabled
        self.needsConfirmation = needsConfirmation
        self.needsConfirmationText = needsConfirmationText
        self.needsConfirmationHighlighted = needsConfirmationHighlighted
        self.expiredPending = expiredPending
        self.lastRunAt = lastRunAt
        self.splashDot = splashDot
        self.ollamaDot = ollamaDot
        self.panelOpenLatency = panelOpenLatency
        self.problems = problems
        self.showProblemsBanner = showProblemsBanner
    }
}

/// How the 维护 page should present health: cached paint, first load, or failure.
public enum HealthSummaryPresentation: Equatable, Sendable {
    /// Paint the last snapshot; a background refresh must not flash loading.
    case showCached
    /// First visit with nothing cached yet.
    case loading
    /// Request failed and there is no cached snapshot.
    case failed
}

/// Cache-first health presentation and human-readable formatting.
public enum HealthSummaryLogic {
    public static let failedMessage = "无法读取状态"
    public static let retryTitle = "重试"
    public static let refreshTitle = "刷新"
    public static let sectionTitle = "运行状态"
    public static let rowTables: [(key: String, label: String)] = [
        ("automations", "automations"),
        ("runs", "runs"),
        ("chat_sessions", "chat_sessions"),
        ("chat_messages", "chat_messages"),
        ("audit_log", "audit_log"),
        ("confirmation_tokens", "confirmation_tokens"),
    ]

    /// Keep last snapshot on screen; only show failure when there is nothing to paint.
    public static func presentation(
        hasCachedSummary: Bool,
        lastFetchFailed: Bool
    ) -> HealthSummaryPresentation {
        if hasCachedSummary { return .showCached }
        if lastFetchFailed { return .failed }
        return .loading
    }

    /// Silent enter-tab refresh is allowed when we already have something to paint.
    public static func shouldSilentRefreshOnEnter(
        hasCachedSummary: Bool,
        isExplicitRefresh: Bool,
        isAlreadyRefreshing: Bool
    ) -> Bool {
        guard !isExplicitRefresh, !isAlreadyRefreshing else { return false }
        return hasCachedSummary
    }

    /// First enter with no cache should fetch without treating it as a user refresh.
    public static func shouldFetchOnEnter(
        hasCachedSummary: Bool,
        isAlreadyRefreshing: Bool
    ) -> Bool {
        !hasCachedSummary && !isAlreadyRefreshing
    }

    /// Daemon uptime. Examples: `<1m`, `12m`, `1h 12m`.
    public static func formatUptime(seconds: UInt64) -> String {
        if seconds < 60 { return "<1m" }
        let hours = seconds / 3600
        let minutes = (seconds % 3600) / 60
        if hours == 0 { return "\(minutes)m" }
        if minutes == 0 { return "\(hours)h" }
        return "\(hours)h \(minutes)m"
    }

    /// Database size. Examples: `0 KB`, `4 KB`, `1.5 MB`.
    public static func formatSize(bytes: UInt64?) -> String {
        guard let bytes else { return "—" }
        if bytes == 0 { return "0 KB" }
        let kb = 1024.0
        let mb = kb * 1024.0
        if Double(bytes) < mb {
            let value = Double(bytes) / kb
            return formatUnit(value, unit: "KB")
        }
        let value = Double(bytes) / mb
        return formatUnit(value, unit: "MB")
    }

    public static func formatCount(_ value: Int?) -> String {
        guard let value else { return "—" }
        return "\(value)"
    }

    public static func engineDot(_ raw: String?) -> HealthEngineDot {
        switch raw?.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "running": return .running
        case "stopped": return .stopped
        default: return .unknown
        }
    }

    public static func display(
        _ summary: HealthSummary,
        now: Date = Date()
    ) -> HealthSummaryDisplay {
        let rows = summary.db.rows
        let counts: [(String, Int?)] = [
            ("automations", rows.automations),
            ("runs", rows.runs),
            ("chat_sessions", rows.chatSessions),
            ("chat_messages", rows.chatMessages),
            ("audit_log", rows.auditLog),
            ("confirmation_tokens", rows.confirmationTokens),
        ]
        let needs = summary.automation.needsConfirmation ?? 0
        let lastRun: String
        if let ts = summary.automation.lastRunAt, ts > 0 {
            lastRun = TimeDisplay.formatRelativePast(ts, now: now)
        } else {
            lastRun = "从未运行"
        }
        let problems = summary.problems
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        return HealthSummaryDisplay(
            daemonVersion: nonempty(summary.daemon.version) ?? "—",
            daemonPid: summary.daemon.pid.map(String.init) ?? "—",
            daemonUptime: summary.daemon.uptimeSecs.map(formatUptime(seconds:)) ?? "—",
            dbSchema: summary.db.schema.map(String.init) ?? "—",
            dbSize: formatSize(bytes: summary.db.sizeBytes),
            rowCounts: counts.map { key, value in
                HealthRowCountLine(table: key, label: key, countText: formatCount(value))
            },
            automationEnabled: formatCount(summary.automation.enabled),
            needsConfirmation: needs,
            needsConfirmationText: formatCount(summary.automation.needsConfirmation),
            needsConfirmationHighlighted: needs > 0,
            expiredPending: formatCount(summary.automation.expiredPending),
            lastRunAt: lastRun,
            splashDot: engineDot(summary.engines.splash),
            ollamaDot: engineDot(summary.engines.ollama),
            panelOpenLatency: PanelOpenPerfLogic.formatLatency(
                p50: summary.perf.panelOpenP50,
                p95: summary.perf.panelOpenP95
            ),
            problems: problems,
            showProblemsBanner: !problems.isEmpty
        )
    }

    /// Plain-text render used by tests and local verification dumps.
    public static func renderText(
        _ summary: HealthSummary,
        now: Date = Date()
    ) -> String {
        let view = display(summary, now: now)
        var lines: [String] = [
            "daemon 版本 \(view.daemonVersion) · pid \(view.daemonPid) · 运行 \(view.daemonUptime)",
            "数据库 schema \(view.dbSchema) · \(view.dbSize)",
        ]
        for row in view.rowCounts {
            lines.append("  \(row.label) \(row.countText)")
        }
        let confirmMark = view.needsConfirmationHighlighted ? " !" : ""
        lines.append(
            "自动化 enabled \(view.automationEnabled) · needsConfirmation \(view.needsConfirmationText)\(confirmMark) · expiredPending \(view.expiredPending) · lastRunAt \(view.lastRunAt)"
        )
        lines.append(
            "引擎 Splash \(view.splashDot.glyph) \(view.splashDot.label) · Ollama \(view.ollamaDot.glyph) \(view.ollamaDot.label)"
        )
        lines.append("\(PanelOpenPerfLogic.latencyTitle) \(view.panelOpenLatency)")
        if view.showProblemsBanner {
            lines.append("problems:")
            for problem in view.problems {
                lines.append("  - \(problem)")
            }
        } else {
            lines.append("problems: (none)")
        }
        return lines.joined(separator: "\n")
    }

    public static func failedRenderText() -> String {
        "\(failedMessage)\n\(retryTitle)"
    }

    private static func formatUnit(_ value: Double, unit: String) -> String {
        if abs(value - value.rounded()) < 0.05 {
            return "\(Int(value.rounded())) \(unit)"
        }
        return String(format: "%.1f \(unit)", value)
    }

    private static func nonempty(_ value: String?) -> String? {
        guard let trimmed = value?.trimmingCharacters(in: .whitespacesAndNewlines), !trimmed.isEmpty
        else { return nil }
        return trimmed
    }
}
