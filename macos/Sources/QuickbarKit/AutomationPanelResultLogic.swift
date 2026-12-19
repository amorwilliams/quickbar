import Foundation

/// In-panel presentation for automations whose `resultsTo` is `panel`.
///
/// Real tool output comes from `capabilityResultText`, never the agent's
/// plan-style `outputSummary`. Running / failed states reuse
/// `AutomationRunStatusKind`.
public enum AutomationPanelResultLogic {
    public static let rowDisplayLimit = 36
    public static let panelDisplayLimit = 80

    public static func normalizedDestination(_ resultsTo: String?) -> String {
        (resultsTo ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
    }

    public static func isPanelDestination(_ resultsTo: String?) -> Bool {
        normalizedDestination(resultsTo) == "panel"
    }

    /// `panel` results stay in Spotlight. Notification / reminder still post
    /// a system notification; history / none stay silent.
    public static func postsSystemNotification(resultsTo: String?) -> Bool {
        switch normalizedDestination(resultsTo) {
        case "panel", "history", "none":
            return false
        default:
            return true
        }
    }

    public static func detailsButtonTitle(resultsTo: String?) -> String {
        isPanelDestination(resultsTo) ? "结果" : "日志"
    }

    /// Full result text for copy / tooltip. Prefer real capability output.
    public static func fullResultText(_ latest: AutomationLatestRunSummary) -> String? {
        switch latest.kind {
        case .running, .queued:
            return latest.kind.label
        case .failed, .needsConfirmation, .cancelled, .skipped:
            if let reason = latest.reasonSummary, !reason.isEmpty { return reason }
            return latest.capabilityResultText
        case .succeeded, .unknown:
            if let result = latest.capabilityResultText, !result.isEmpty { return result }
            if latest.kind == .succeeded { return nil }
            return latest.reasonSummary
        }
    }

    public static func truncated(_ text: String, limit: Int) -> String {
        guard limit > 0, text.count > limit else { return text }
        return String(text.prefix(limit)) + "…"
    }

    /// Compact row line for `resultsTo == panel`. Other destinations keep the
    /// existing last-run subtitle.
    public static func panelRowLine(
        latest: AutomationLatestRunSummary,
        timeZone: TimeZone = .current,
        limit: Int = rowDisplayLimit
    ) -> String {
        var parts: [String] = ["上次运行"]
        if let at = latest.displayAt {
            parts.append(TimeDisplay.formatClock(at, timeZone: timeZone))
        } else {
            parts.append("—")
        }
        parts.append(latest.kind.label)
        if latest.kind != .running, latest.kind != .queued,
           let text = extraRowText(latest)
        {
            parts.append(truncated(text, limit: limit))
        }
        return parts.joined(separator: " · ")
    }

    public static func panelRowTooltip(
        latest: AutomationLatestRunSummary,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        var parts: [String] = ["上次运行"]
        if let at = latest.displayAt {
            parts.append(
                TimeDisplay.formatRelativePast(at, now: now, calendar: calendar, timeZone: timeZone)
            )
            parts.append(TimeDisplay.formatClock(at, timeZone: timeZone))
        }
        parts.append(latest.kind.label)
        if let text = extraRowText(latest) {
            parts.append(text)
        }
        return parts.joined(separator: " · ")
    }

    /// Result / reason appended after the status label. Cancelled never repeats
    /// `error`; other statuses omit text that only restates the status label.
    public static func extraRowText(_ latest: AutomationLatestRunSummary) -> String? {
        if latest.kind == .cancelled { return nil }
        guard let text = fullResultText(latest)?
            .trimmingCharacters(in: .whitespacesAndNewlines),
              !text.isEmpty
        else { return nil }
        if text == latest.kind.label { return nil }
        return text
    }

    /// Header block for the run-detail panel: status + truncated result.
    public static func detailHeader(
        latest: AutomationLatestRunSummary?,
        limit: Int = panelDisplayLimit
    ) -> (status: String, body: String, full: String)? {
        guard let latest else { return nil }
        let extra = extraRowText(latest)
        let full = extra ?? latest.kind.label
        return (
            status: latest.kind.label,
            body: extra.map { truncated($0, limit: limit) } ?? "",
            full: full
        )
    }
}
