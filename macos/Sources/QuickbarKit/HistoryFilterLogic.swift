import Foundation

/// Lightweight local filters for the operations-history list.
/// Applied only to already-fetched audit / search rows; no extra IPC.
public enum HistoryFilterLogic {
    public static let emptyMatchCopy = "没有匹配的记录"
    public static let topToolLimit = 5

    public enum Status: String, Equatable, Sendable, CaseIterable {
        case all
        case success
        case failure

        public var title: String {
            switch self {
            case .all: return "全部"
            case .success: return "成功"
            case .failure: return "失败"
            }
        }
    }

    public enum TimeRange: String, Equatable, Sendable, CaseIterable {
        case all
        case today
        case last7Days

        public var title: String {
            switch self {
            case .all: return "全部"
            case .today: return "今天"
            case .last7Days: return "近 7 天"
            }
        }
    }

    public struct State: Equatable, Sendable {
        public var status: Status
        public var time: TimeRange
        /// `nil` means 全部.
        public var toolId: String?

        public init(
            status: Status = .all,
            time: TimeRange = .all,
            toolId: String? = nil
        ) {
            self.status = status
            self.time = time
            self.toolId = toolId
        }

        public var isActive: Bool {
            status != .all || time != .all || toolId != nil
        }
    }

    public struct Entry: Equatable, Sendable {
        public var ok: Bool
        /// Unix seconds (`ts_start`).
        public var tsStart: UInt64
        public var toolId: String
        public var toolName: String
        public var haystack: String

        public init(
            ok: Bool,
            tsStart: UInt64,
            toolId: String,
            toolName: String,
            haystack: String = ""
        ) {
            self.ok = ok
            self.tsStart = tsStart
            self.toolId = toolId
            self.toolName = toolName
            self.haystack = haystack
        }
    }

    public struct ToolChip: Equatable, Sendable {
        public var toolId: String?
        public var title: String
        public var count: Int

        public init(toolId: String?, title: String, count: Int = 0) {
            self.toolId = toolId
            self.title = title
            self.count = count
        }
    }

    public static func appliesOperationFilters(on segment: HistoryPaneSegment) -> Bool {
        segment == .operations
    }

    public static func humanizedToolName(
        toolId: String,
        toolName: String? = nil,
        registryName: String? = nil
    ) -> String {
        if let registryName {
            let trimmed = registryName.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { return trimmed }
        }
        if let toolName {
            let trimmed = toolName.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { return trimmed }
        }
        if toolId == "creator" { return "AI 创建工具" }
        let id = toolId.trimmingCharacters(in: .whitespacesAndNewlines)
        return id.isEmpty ? "未知工具" : id
    }

    public static func entry(from record: AuditRecord, title: String, registryName: String? = nil) -> Entry {
        let name = humanizedToolName(toolId: record.toolId, registryName: registryName)
        return Entry(
            ok: record.ok,
            tsStart: record.tsStart,
            toolId: record.toolId,
            toolName: name,
            haystack: [title, name, record.toolId, record.actionId, record.message, record.error]
                .compactMap { $0 }
                .joined(separator: " ")
        )
    }

    public static func entry(from hit: HistoryHit, registryName: String? = nil) -> Entry {
        let name = humanizedToolName(
            toolId: hit.toolId,
            toolName: hit.toolName,
            registryName: registryName
        )
        let action = (hit.actionLabel?.isEmpty == false ? hit.actionLabel! : hit.actionId)
        return Entry(
            ok: hit.ok,
            tsStart: hit.tsStart,
            toolId: hit.toolId,
            toolName: name,
            haystack: [name, hit.toolId, action, hit.actionId, hit.message, hit.error]
                .compactMap { $0 }
                .joined(separator: " ")
        )
    }

    /// Top tools by occurrence in the fetched set. Ties break by humanised name.
    public static func topToolChips(
        from entries: [Entry],
        selectedToolId: String? = nil,
        limit: Int = topToolLimit
    ) -> [ToolChip] {
        var counts: [String: (name: String, count: Int)] = [:]
        for entry in entries {
            let id = entry.toolId
            guard !id.isEmpty else { continue }
            if var existing = counts[id] {
                existing.count += 1
                if existing.name.isEmpty { existing.name = entry.toolName }
                counts[id] = existing
            } else {
                counts[id] = (entry.toolName, 1)
            }
        }
        var ranked = counts.map { id, value in
            (id: id, name: value.name.isEmpty ? id : value.name, count: value.count)
        }
        ranked.sort { lhs, rhs in
            if lhs.count != rhs.count { return lhs.count > rhs.count }
            return lhs.name.localizedStandardCompare(rhs.name) == .orderedAscending
        }
        var chips = [ToolChip(toolId: nil, title: "全部", count: entries.count)]
        var used = Set<String>()
        for item in ranked.prefix(max(0, limit)) {
            chips.append(ToolChip(toolId: item.id, title: item.name, count: item.count))
            used.insert(item.id)
        }
        if let selected = selectedToolId, !selected.isEmpty, !used.contains(selected),
           let extra = counts[selected]
        {
            chips.append(
                ToolChip(
                    toolId: selected,
                    title: extra.name.isEmpty ? selected : extra.name,
                    count: extra.count
                )
            )
        } else if let selected = selectedToolId, !selected.isEmpty, !used.contains(selected) {
            chips.append(ToolChip(toolId: selected, title: selected, count: 0))
        }
        return chips
    }

    public static func matchesTime(
        tsStart: UInt64,
        range: TimeRange,
        now: Date = Date(),
        calendar: Calendar = .current
    ) -> Bool {
        switch range {
        case .all:
            return true
        case .today:
            guard tsStart > 0 else { return false }
            let date = Date(timeIntervalSince1970: TimeInterval(tsStart))
            return calendar.isDate(date, inSameDayAs: now)
        case .last7Days:
            guard tsStart > 0 else { return false }
            let date = Date(timeIntervalSince1970: TimeInterval(tsStart))
            guard let start = calendar.date(byAdding: .day, value: -6, to: calendar.startOfDay(for: now))
            else { return false }
            return date >= start && date <= now.addingTimeInterval(1)
        }
    }

    public static func matchesKeyword(_ haystack: String, query: String) -> Bool {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return true }
        return haystack.range(of: q, options: [.caseInsensitive, .diacriticInsensitive]) != nil
    }

    /// Local overlay of status + time + tool, optionally AND a keyword.
    public static func apply(
        _ entries: [Entry],
        filters: State,
        query: String = "",
        now: Date = Date(),
        calendar: Calendar = .current
    ) -> [Entry] {
        entries.filter { entry in
            if filters.status == .success, !entry.ok { return false }
            if filters.status == .failure, entry.ok { return false }
            if let toolId = filters.toolId, !toolId.isEmpty, entry.toolId != toolId { return false }
            if !matchesTime(tsStart: entry.tsStart, range: filters.time, now: now, calendar: calendar) {
                return false
            }
            if !matchesKeyword(entry.haystack, query: query) { return false }
            return true
        }
    }

    public static func applyIndices(
        count: Int,
        filters: State,
        query: String = "",
        now: Date = Date(),
        calendar: Calendar = .current,
        entryAt: (Int) -> Entry
    ) -> [Int] {
        var indices: [Int] = []
        for i in 0..<count {
            let kept = apply([entryAt(i)], filters: filters, query: query, now: now, calendar: calendar)
            if !kept.isEmpty { indices.append(i) }
        }
        return indices
    }

    /// Chat-records pane: keyword only. Status / time / tool filters are ignored.
    public static func chatRows(
        _ rows: [ChatHistoryRow],
        filters: State,
        query: String
    ) -> [ChatHistoryRow] {
        _ = filters
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return rows }
        return rows.filter { row in
            matchesKeyword(row.title, query: q) || matchesKeyword(row.snippet, query: q)
        }
    }

    public static func countCopy(_ count: Int) -> String {
        "\(count) 条"
    }

    public static func emptyCopy(
        fetchedCount: Int,
        filteredCount: Int,
        query: String,
        filters: State
    ) -> String? {
        guard filteredCount == 0 else { return nil }
        let searching = !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        if searching || filters.isActive || fetchedCount > 0 {
            return emptyMatchCopy
        }
        return nil
    }
}
