import Foundation

/// Last-used timestamp (unix seconds) and invocation count for one tool.
public struct ToolUsageStat: Equatable, Sendable {
    public var lastUsedAt: UInt64?
    public var count: Int

    public init(lastUsedAt: UInt64? = nil, count: Int = 0) {
        self.lastUsedAt = lastUsedAt
        self.count = count
    }

    public var hasRecord: Bool { count > 0 || (lastUsedAt ?? 0) > 0 }
}

/// Display-only usage captions for Settings → 工具. Does not affect sort order.
public enum ToolUsageStatsLogic {
    public static let unusedCaption = "未使用"

    /// Example: `上次使用 3 分钟前 · 共 128 次`. Missing records → `未使用`.
    public static func caption(
        _ stat: ToolUsageStat?,
        now: Date = Date()
    ) -> String {
        guard let stat, stat.hasRecord else { return unusedCaption }
        let count = max(stat.count, 1)
        if let ts = stat.lastUsedAt, ts > 0 {
            let relative = relativePast(unixSeconds: ts, now: now)
            return "上次使用 \(relative) · 共 \(count) 次"
        }
        return "共 \(count) 次"
    }

    public static func caption(
        toolId: String,
        stats: [String: ToolUsageStat],
        now: Date = Date()
    ) -> String {
        caption(stats[toolId], now: now)
    }

    /// Parse `preferences.json` usage events (`ts` unix seconds, `tool` id).
    public static func aggregateFromPreferencesJSON(_ data: Data) -> [String: ToolUsageStat] {
        guard
            let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
            let events = obj["usage"] as? [[String: Any]]
        else { return [:] }
        var stats: [String: ToolUsageStat] = [:]
        for event in events {
            let tool = stringValue(event["tool"])
            guard !tool.isEmpty else { continue }
            let ts = uintValue(event["ts"])
            var current = stats[tool] ?? ToolUsageStat()
            current.count += 1
            if let ts, ts > (current.lastUsedAt ?? 0) {
                current.lastUsedAt = ts
            }
            stats[tool] = current
        }
        return stats
    }

    /// Fallback when usage events are missing: count audit rows per `tool_id`.
    public static func aggregateFromAudit(
        _ records: [(toolId: String, tsStart: UInt64)]
    ) -> [String: ToolUsageStat] {
        var stats: [String: ToolUsageStat] = [:]
        for record in records {
            let tool = normalizedToolId(record.toolId)
            guard !tool.isEmpty else { continue }
            var current = stats[tool] ?? ToolUsageStat()
            current.count += 1
            if record.tsStart > (current.lastUsedAt ?? 0) {
                current.lastUsedAt = record.tsStart
            }
            stats[tool] = current
        }
        return stats
    }

    /// Prefer usage-event stats; fill gaps from audit without changing tool order.
    public static func merged(
        usage: [String: ToolUsageStat],
        audit: [String: ToolUsageStat]
    ) -> [String: ToolUsageStat] {
        var merged = usage
        for (tool, stat) in audit where merged[tool]?.hasRecord != true {
            merged[tool] = stat
        }
        return merged
    }

    /// `tool:foo:bar` capability ids collapse to `foo` so audit fallback can match.
    public static func normalizedToolId(_ raw: String) -> String {
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.hasPrefix("tool:") {
            let rest = trimmed.dropFirst(5)
            if let colon = rest.firstIndex(of: ":") {
                return String(rest[..<colon])
            }
            return String(rest)
        }
        return trimmed
    }

    /// Truncate a caption for a single settings line; tooltip keeps the full text.
    public static func truncatedCaption(_ text: String, maxChars: Int = 42) -> String {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard maxChars > 0, trimmed.count > maxChars else { return trimmed }
        let end = trimmed.index(trimmed.startIndex, offsetBy: maxChars)
        return String(trimmed[..<end]) + "…"
    }

    private static func relativePast(unixSeconds: UInt64, now: Date) -> String {
        // Audit / prefs timestamps are unix seconds; values that already look like
        // milliseconds (13 digits) are left as-is.
        let millis = unixSeconds > 10_000_000_000 ? unixSeconds : unixSeconds * 1000
        return TimeDisplay.formatRelativePast(millis, now: now)
    }

    private static func stringValue(_ raw: Any?) -> String {
        if let s = raw as? String {
            return s.trimmingCharacters(in: .whitespacesAndNewlines)
        }
        return ""
    }

    private static func uintValue(_ raw: Any?) -> UInt64? {
        if let n = raw as? UInt64 { return n }
        if let n = raw as? Int, n >= 0 { return UInt64(n) }
        if let n = raw as? Double, n >= 0 { return UInt64(n) }
        if let n = raw as? NSNumber { return n.uint64Value }
        if let s = raw as? String, let n = UInt64(s) { return n }
        return nil
    }
}
