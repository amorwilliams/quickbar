import Foundation

/// History tab pane: existing audit history vs chat records.
public enum HistoryPaneSegment: String, Equatable, Sendable {
    case operations
    case chats
}

/// One `chat_search` hit (camelCase IPC).
public struct ChatSearchHit: Decodable, Equatable, Sendable {
    public let sessionId: String
    public let role: String
    public let snippet: String
    public let createdAt: UInt64

    enum CodingKeys: String, CodingKey {
        case sessionId, role, snippet, createdAt
        case session_id, created_at
    }

    public init(sessionId: String, role: String, snippet: String, createdAt: UInt64) {
        self.sessionId = sessionId
        self.role = role
        self.snippet = snippet
        self.createdAt = createdAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        sessionId = try c.decodeIfPresent(String.self, forKey: .sessionId)
            ?? c.decodeIfPresent(String.self, forKey: .session_id)
            ?? ""
        role = try c.decodeIfPresent(String.self, forKey: .role) ?? "user"
        snippet = try c.decodeIfPresent(String.self, forKey: .snippet) ?? ""
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .created_at)
            ?? 0
    }
}

/// Row shown in the chat-records list.
public struct ChatHistoryRow: Equatable, Sendable {
    public let sessionId: String
    public let title: String
    public let snippet: String
    public let createdAt: UInt64
    public let timeLabel: String
    public let model: String?
    public let effort: String?
    public let highlightQuery: String

    public init(
        sessionId: String,
        title: String,
        snippet: String,
        createdAt: UInt64,
        timeLabel: String,
        model: String? = nil,
        effort: String? = nil,
        highlightQuery: String = ""
    ) {
        self.sessionId = sessionId
        self.title = title
        self.snippet = snippet
        self.createdAt = createdAt
        self.timeLabel = timeLabel
        self.model = model
        self.effort = effort
        self.highlightQuery = highlightQuery
    }
}

public enum ChatHistoryListState: Equatable, Sendable {
    case recent([ChatHistoryRow])
    case matches([ChatHistoryRow])
    case noMatches
    case noRecent
}

/// Target of opening a chat-history row: existing session, never a new chat.
public struct ChatHistoryOpenTarget: Equatable, Sendable {
    public let sessionId: String
    public let model: String?
    public let effort: String?

    public init(sessionId: String, model: String? = nil, effort: String? = nil) {
        self.sessionId = sessionId
        self.model = model
        self.effort = effort
    }
}

/// Pure mapping / empty-state / selection logic for chat-record search UI.
public enum ChatHistoryLogic {
    public static let debounceSeconds: TimeInterval = 0.2
    public static let listLimit = 20
    public static let emptyMatchCopy = "没有匹配的聊天"
    public static let emptyRecentCopy = "暂无聊天记录"
    public static let recentMetaCopy = "最近聊天"
    public static let untitledFallback = "未命名聊天"

    public static func isBlankQuery(_ query: String) -> Bool {
        query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// Session title, or the first-message preview when the title is empty / placeholder.
    public static func displayTitle(
        title: String?,
        preview: String?,
        snippet: String? = nil
    ) -> String {
        let trimmedTitle = title?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if !trimmedTitle.isEmpty, trimmedTitle != "新聊天" {
            return trimmedTitle
        }
        if let preview {
            let p = preview.trimmingCharacters(in: .whitespacesAndNewlines)
            if !p.isEmpty { return p }
        }
        if let snippet {
            let s = snippet.trimmingCharacters(in: .whitespacesAndNewlines)
            if !s.isEmpty { return s }
        }
        return untitledFallback
    }

    public static func relativeTime(
        _ millis: UInt64,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> String {
        guard millis > 0 else { return "" }
        var cal = calendar
        cal.timeZone = timeZone
        let date = Date(timeIntervalSince1970: TimeInterval(millis) / 1000.0)
        let clock = clockFormatter(timeZone: timeZone)
        let stamp = stampFormatter(timeZone: timeZone)
        if cal.isDate(date, inSameDayAs: now) {
            return "今天 \(clock.string(from: date))"
        }
        if let yesterday = cal.date(byAdding: .day, value: -1, to: now),
           cal.isDate(date, inSameDayAs: yesterday)
        {
            return "昨天 \(clock.string(from: date))"
        }
        return stamp.string(from: date)
    }

    /// Map `chat_search` hits to list rows. Collapses multiple hits in one session.
    public static func rowsFromSearch(
        hits: [ChatSearchHit],
        sessions: [ChatSessionSummaryView],
        query: String,
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> [ChatHistoryRow] {
        let byId = Dictionary(uniqueKeysWithValues: sessions.map { ($0.id, $0) })
        var seen = Set<String>()
        var rows: [ChatHistoryRow] = []
        let highlight = query.trimmingCharacters(in: .whitespacesAndNewlines)
        for hit in hits {
            let sid = hit.sessionId
            guard !sid.isEmpty, !seen.contains(sid) else { continue }
            seen.insert(sid)
            let session = byId[sid]
            let title = displayTitle(
                title: session?.title,
                preview: session?.preview,
                snippet: hit.snippet
            )
            let snippet = hit.snippet.trimmingCharacters(in: .whitespacesAndNewlines)
            rows.append(
                ChatHistoryRow(
                    sessionId: sid,
                    title: title,
                    snippet: snippet.isEmpty ? (session?.preview ?? "") : snippet,
                    createdAt: hit.createdAt,
                    timeLabel: relativeTime(
                        hit.createdAt,
                        now: now,
                        calendar: calendar,
                        timeZone: timeZone
                    ),
                    model: session?.model,
                    effort: session?.effort,
                    highlightQuery: highlight
                )
            )
            if rows.count >= listLimit { break }
        }
        return rows
    }

    /// Empty query → recent chats from `chat_list` (max 20).
    public static func rowsFromRecent(
        sessions: [ChatSessionSummaryView],
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> [ChatHistoryRow] {
        sessions.prefix(listLimit).map { session in
            let preview = session.preview?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let stamp = session.updatedAt > 0 ? session.updatedAt : session.createdAt
            return ChatHistoryRow(
                sessionId: session.id,
                title: displayTitle(title: session.title, preview: session.preview),
                snippet: preview,
                createdAt: stamp,
                timeLabel: relativeTime(stamp, now: now, calendar: calendar, timeZone: timeZone),
                model: session.model,
                effort: session.effort,
                highlightQuery: ""
            )
        }
    }

    public static func listState(
        query: String,
        searchHits: [ChatSearchHit],
        recentSessions: [ChatSessionSummaryView],
        now: Date = Date(),
        calendar: Calendar = .current,
        timeZone: TimeZone = .current
    ) -> ChatHistoryListState {
        if isBlankQuery(query) {
            let rows = rowsFromRecent(
                sessions: recentSessions,
                now: now,
                calendar: calendar,
                timeZone: timeZone
            )
            return rows.isEmpty ? .noRecent : .recent(rows)
        }
        let rows = rowsFromSearch(
            hits: searchHits,
            sessions: recentSessions,
            query: query,
            now: now,
            calendar: calendar,
            timeZone: timeZone
        )
        return rows.isEmpty ? .noMatches : .matches(rows)
    }

    public static func rows(from state: ChatHistoryListState) -> [ChatHistoryRow] {
        switch state {
        case .recent(let rows), .matches(let rows): return rows
        case .noMatches, .noRecent: return []
        }
    }

    public static func emptyCopy(for state: ChatHistoryListState) -> String? {
        switch state {
        case .noMatches: return emptyMatchCopy
        case .noRecent: return emptyRecentCopy
        case .recent, .matches: return nil
        }
    }

    /// Selected row → existing session id + stored model / effort (no new chat).
    public static func openTarget(
        rows: [ChatHistoryRow],
        selectedIndex: Int
    ) -> ChatHistoryOpenTarget? {
        guard !rows.isEmpty else { return nil }
        let idx = min(max(0, selectedIndex), rows.count - 1)
        let row = rows[idx]
        guard !row.sessionId.isEmpty else { return nil }
        return ChatHistoryOpenTarget(
            sessionId: row.sessionId,
            model: row.model,
            effort: row.effort
        )
    }

    /// Case-insensitive UTF-16 ranges of `query` inside `text` for highlight.
    public static func highlightRanges(in text: String, query: String) -> [NSRange] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty, !text.isEmpty else { return [] }
        let ns = text as NSString
        var ranges: [NSRange] = []
        var search = NSRange(location: 0, length: ns.length)
        while search.length > 0 {
            let found = ns.range(of: q, options: [.caseInsensitive, .diacriticInsensitive], range: search)
            if found.location == NSNotFound { break }
            ranges.append(found)
            let next = found.location + max(found.length, 1)
            if next >= ns.length { break }
            search = NSRange(location: next, length: ns.length - next)
        }
        return ranges
    }

    private static func clockFormatter(timeZone: TimeZone) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.timeZone = timeZone
        f.dateFormat = "HH:mm"
        return f
    }

    private static func stampFormatter(timeZone: TimeZone) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.timeZone = timeZone
        f.dateFormat = "MM-dd HH:mm"
        return f
    }
}
