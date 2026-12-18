import Foundation

public struct ActionMatch: Equatable, Identifiable, Sendable {
    public enum Kind: String, Sendable {
        case action
        case model
        case aiCreate = "ai_create"
        case aiSuggest = "ai_suggest"
        case automationCreate = "automation_create"
        case history
    }

    public enum Source: String, Sendable {
        case local
        case index
        case localSemantic = "local_semantic"
        case aiSuggest = "ai_suggest"
        case aiCreate = "ai_create"
        case automationCreate = "automation_create"
        case history
        case model
    }

    public var toolId: String
    public var toolName: String
    public var actionId: String
    public var modelId: String?
    public var label: String
    public var key: String
    public var kind: Kind
    public var score: Double
    public var pinned: Bool
    public var usageScore: Double
    public var statusKind: String?
    public var statusText: String?
    public var iconUrl: String?
    public var iconGlyph: String?
    public var source: Source
    public var requiresConfirm: Bool
    public var reason: String?
    public var occurrences: Int?
    public var matchKind: String?

    public var mergeKey: String { "\(key):\(toolId):\(actionId):\(modelId ?? "")" }
    public var id: String { "\(source.rawValue):\(mergeKey)" }

    public init(
        toolId: String,
        toolName: String,
        actionId: String,
        modelId: String? = nil,
        label: String,
        key: String,
        kind: Kind,
        score: Double,
        pinned: Bool = false,
        usageScore: Double = 0,
        statusKind: String? = nil,
        statusText: String? = nil,
        iconUrl: String? = nil,
        iconGlyph: String? = nil,
        source: Source = .local,
        requiresConfirm: Bool = false,
        reason: String? = nil,
        occurrences: Int? = nil,
        matchKind: String? = nil
    ) {
        self.toolId = toolId
        self.toolName = toolName
        self.actionId = actionId
        self.modelId = modelId
        self.label = label
        self.key = key
        self.kind = kind
        self.score = score
        self.pinned = pinned
        self.usageScore = usageScore
        self.statusKind = statusKind
        self.statusText = statusText
        self.iconUrl = iconUrl
        self.iconGlyph = iconGlyph
        self.source = source
        self.requiresConfirm = requiresConfirm
        self.reason = reason
        self.occurrences = occurrences
        self.matchKind = matchKind
    }
}

public enum ActionSearch {
    private static let exact: Double = 100
    private static let prefix: Double = 80
    private static let substr: Double = 60
    private static let fuzzy: Double = 40

    public static let otherGroup = "其他"

    public static func matchScore(hay: String, query: String) -> Double {
        if query.isEmpty { return 0 }
        let h = hay.lowercased()
        let needle = query.lowercased()
        if h == needle { return exact }
        if h.hasPrefix(needle) { return prefix }
        if h.contains(needle) { return substr }
        var i = needle.startIndex
        for ch in h {
            if i < needle.endIndex, ch == needle[i] {
                i = needle.index(after: i)
            }
            if i >= needle.endIndex { return fuzzy }
        }
        return 0
    }

    public static func bestFieldScore(fields: [String], query: String) -> Double {
        fields.map { matchScore(hay: $0, query: query) }.max() ?? 0
    }

    public static func looksLikeNaturalLanguage(_ q: String) -> Bool {
        let s = q.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.isEmpty { return false }
        if s.rangeOfCharacter(from: .whitespacesAndNewlines) != nil { return true }
        if s.unicodeScalars.contains(where: { (0x4E00...0x9FFF).contains($0.value) }), s.count >= 4 {
            return true
        }
        if s.count >= 12 { return true }
        let prefixes = ["帮", "请", "做", "写", "创建", "生成", "做一个", "帮我"]
        for p in prefixes where s.hasPrefix(p) { return true }
        return false
    }

    public static func shouldShowAiCreate(query: String, hitCount: Int) -> Bool {
        let s = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.isEmpty { return false }
        if hitCount == 0 { return true }
        return looksLikeNaturalLanguage(s)
    }

    public static func toolGroupName(_ tool: ToolView) -> String {
        let g = (tool.group ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return g.isEmpty ? otherGroup : g
    }

    public static func groupToolsInOrder(_ tools: [ToolView]) -> [(name: String, tools: [ToolView])] {
        var map: [(String, [ToolView])] = []
        var index: [String: Int] = [:]
        var other: [ToolView] = []
        for t in tools {
            let name = toolGroupName(t)
            if name == otherGroup {
                other.append(t)
                continue
            }
            if let i = index[name] {
                map[i].1.append(t)
            } else {
                index[name] = map.count
                map.append((name, [t]))
            }
        }
        if !other.isEmpty {
            map.append((otherGroup, other))
        }
        return map.map { (name: $0.0, tools: $0.1) }
    }

    public static func statusKind(of tool: ToolView) -> String {
        switch tool.status.kind {
        case .running:
            return tool.status.weightsReleased ? "dormant" : "running"
        case .stopped:
            return "stopped"
        case .unknown:
            return "unknown"
        }
    }

    public static func shortStatus(of tool: ToolView) -> String {
        switch tool.status.kind {
        case .running:
            if tool.status.weightsReleased { return "已休眠" }
            if let model = tool.status.model, !model.isEmpty {
                return model.replacingOccurrences(of: "local/", with: "")
            }
            return "运行中"
        case .stopped:
            return "已停止"
        case .unknown:
            return tool.status.label.isEmpty ? "未知" : tool.status.label
        }
    }

    public static func rankActionMatches(tools: [ToolView], query raw: String) -> [ActionMatch] {
        let q = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if q.isEmpty { return [] }
        var hits: [ActionMatch] = []
        for tool in tools {
            let toolScore = bestFieldScore(
                fields: [tool.id, tool.name, tool.group ?? ""],
                query: q
            )
            for target in allActionTargets(tool) {
                let actionScore = bestFieldScore(
                    fields: [target.label, target.actionId, target.model ?? "", tool.id, tool.name],
                    query: q
                )
                let score = max(toolScore, actionScore)
                guard score > 0 else { continue }
                let label: String
                if target.kind == .model {
                    label = target.label.hasPrefix("启动") ? target.label : "启动 \(target.label)"
                } else {
                    label = target.label
                }
                let action = tool.actions.first(where: { $0.id == target.actionId })
                hits.append(ActionMatch(
                    toolId: tool.id,
                    toolName: tool.name,
                    actionId: target.actionId,
                    modelId: target.model,
                    label: label,
                    key: target.key,
                    kind: target.kind,
                    score: score,
                    pinned: tool.pinned,
                    usageScore: tool.usageScore,
                    statusKind: statusKind(of: tool),
                    statusText: shortStatus(of: tool),
                    iconUrl: tool.iconUrl,
                    iconGlyph: tool.iconGlyph,
                    source: .local,
                    requiresConfirm: (action?.requiresConfirm ?? false) || (action?.confirm ?? false)
                ))
            }
        }
        hits.sort { a, b in
            if a.score != b.score { return a.score > b.score }
            if a.pinned != b.pinned { return a.pinned && !b.pinned }
            if a.usageScore != b.usageScore { return a.usageScore > b.usageScore }
            let ra = statusRank(tools.first(where: { $0.id == a.toolId }))
            let rb = statusRank(tools.first(where: { $0.id == b.toolId }))
            if ra != rb { return ra > rb }
            return a.label.localizedStandardCompare(b.label) == .orderedAscending
        }
        return hits
    }

    public static func mergeSearchHits(
        local: [ActionMatch],
        index: [SearchHit],
        tools: [ToolView]
    ) -> [ActionMatch] {
        var byKey: [String: ActionMatch] = [:]
        for m in local {
            byKey[m.mergeKey] = m
        }
        for h in index {
            let tool = tools.first(where: { $0.id == h.toolId })
            let model = h.modelId
            let kind: ActionMatch.Kind = model != nil ? .model : .action
            let key = model.map { "start:\($0)" } ?? h.actionId
            let action = tool?.actions.first(where: { $0.id == h.actionId })
            let source: ActionMatch.Source = h.matchKind == .fuzzy ? .localSemantic : .index
            let mapped = ActionMatch(
                toolId: h.toolId,
                toolName: h.toolName.isEmpty ? (tool?.name ?? h.toolId) : h.toolName,
                actionId: h.actionId,
                modelId: model,
                label: h.label,
                key: key,
                kind: kind,
                score: h.score,
                pinned: tool?.pinned ?? false,
                usageScore: tool?.usageScore ?? 0,
                statusKind: tool.map { statusKind(of: $0) },
                statusText: tool.map { shortStatus(of: $0) },
                iconUrl: tool?.iconUrl,
                iconGlyph: tool?.iconGlyph,
                source: source,
                requiresConfirm: (action?.requiresConfirm ?? false) || (action?.confirm ?? false),
                matchKind: h.matchKind.rawValue
            )
            let id = mapped.mergeKey
            if let existing = byKey[id] {
                if mapped.score >= existing.score {
                    byKey[id] = mapped
                }
            } else {
                byKey[id] = mapped
            }
        }
        return byKey.values.sorted { a, b in
            if a.score != b.score { return a.score > b.score }
            return a.label.localizedStandardCompare(b.label) == .orderedAscending
        }
    }

    public static func mapSuggestions(
        _ candidates: [SuggestionCandidate],
        tools: [ToolView]
    ) -> [ActionMatch] {
        candidates.compactMap { c in
            let kindLower = c.kind.lowercased()
            let actionLower = (c.actionId ?? "").lowercased()
            if kindLower == "automation_create" || actionLower == "automation_create" {
                return ActionMatch(
                    toolId: "",
                    toolName: "AI",
                    actionId: "automation_create",
                    label: c.label,
                    key: "automation_create:\(c.label)",
                    kind: .automationCreate,
                    score: c.confidence ?? 0.55,
                    source: .automationCreate,
                    reason: c.reason
                )
            }
            if kindLower == "create" || kindLower == "ai_create" {
                return ActionMatch(
                    toolId: "",
                    toolName: "AI",
                    actionId: "ai_create",
                    label: c.label,
                    key: "ai_create:\(c.label)",
                    kind: .aiCreate,
                    score: c.confidence ?? 0.5,
                    source: .aiCreate,
                    reason: c.reason
                )
            }
            guard let toolId = c.toolId, !toolId.isEmpty, let actionId = c.actionId, !actionId.isEmpty else {
                return nil
            }
            let tool = tools.first(where: { $0.id == toolId })
            let action = tool?.actions.first(where: { $0.id == actionId })
            return ActionMatch(
                toolId: toolId,
                toolName: tool?.name ?? toolId,
                actionId: actionId,
                modelId: c.modelId,
                label: c.label,
                key: c.modelId.map { "start:\($0)" } ?? actionId,
                kind: c.modelId != nil ? .model : .action,
                score: c.confidence ?? 0.4,
                pinned: tool?.pinned ?? false,
                usageScore: tool?.usageScore ?? 0,
                statusKind: tool.map { statusKind(of: $0) },
                statusText: tool.map { shortStatus(of: $0) },
                iconUrl: tool?.iconUrl,
                iconGlyph: tool?.iconGlyph,
                source: .aiSuggest,
                requiresConfirm: (action?.requiresConfirm ?? false) || (action?.confirm ?? false),
                reason: c.reason
            )
        }
    }

    public static func mapHistoryHits(_ items: [HistoryHit], tools: [ToolView]) -> [ActionMatch] {
        items.map { h in
            let tool = tools.first(where: { $0.id == h.toolId })
            let label = h.actionLabel ?? h.actionId
            return ActionMatch(
                toolId: h.toolId,
                toolName: h.toolName ?? tool?.name ?? h.toolId,
                actionId: h.actionId,
                modelId: h.model,
                label: label,
                key: h.model.map { "hist:\(h.toolId):\(h.actionId):\($0)" } ?? "hist:\(h.toolId):\(h.actionId)",
                kind: .history,
                score: h.score,
                pinned: tool?.pinned ?? false,
                usageScore: tool?.usageScore ?? 0,
                statusKind: tool.map { statusKind(of: $0) },
                statusText: tool.map { shortStatus(of: $0) },
                iconUrl: tool?.iconUrl,
                iconGlyph: tool?.iconGlyph,
                source: .history,
                requiresConfirm: false,
                occurrences: h.occurrences,
                matchKind: h.matchKind
            )
        }
    }

    // MARK: - Private

    private struct Target {
        let key: String
        let actionId: String
        let model: String?
        let kind: ActionMatch.Kind
        let label: String
    }

    private static func allActionTargets(_ tool: ToolView) -> [Target] {
        var out: [Target] = []
        for m in tool.models {
            out.append(Target(
                key: "start:\(m.id)",
                actionId: "start",
                model: m.id,
                kind: .model,
                label: m.label.isEmpty ? m.id : m.label
            ))
        }
        for a in tool.actions where a.id != "start" {
            out.append(Target(
                key: a.id,
                actionId: a.id,
                model: a.model,
                kind: .action,
                label: a.label.isEmpty ? a.id : a.label
            ))
        }
        return out
    }

    private static func statusRank(_ tool: ToolView?) -> Int {
        guard let tool else { return 0 }
        switch tool.status.kind {
        case .running:
            return tool.status.weightsReleased ? 2 : 3
        case .stopped:
            return 1
        case .unknown:
            return 0
        }
    }
}

// MARK: - Ghost completion

public enum GhostKind: String, Equatable, Sendable {
    case match
    case history
    case aiCreate = "ai_create"
}

public struct GhostSuggestion: Equatable, Sendable {
    public var suffix: String
    public var kind: GhostKind

    public init(suffix: String, kind: GhostKind) {
        self.suffix = suffix
        self.kind = kind
    }
}

public enum GhostCompletion {
    public static func suggest(
        query: String,
        history: [String],
        matches: [ActionMatch]
    ) -> GhostSuggestion? {
        if query.isEmpty || query.hasSuffix(" ") { return nil }
        let needle = query.lowercased()

        if let hist = history.first(where: {
            $0.lowercased().hasPrefix(needle) && $0.count > query.count
        }) {
            return GhostSuggestion(suffix: String(hist.dropFirst(query.count)), kind: .history)
        }

        if let best = matches.first(where: { m in
            let label = m.label.lowercased()
            let name = m.toolName.lowercased()
            return (label.hasPrefix(needle) && label.count > needle.count)
                || (name.hasPrefix(needle) && name.count > needle.count)
        }) {
            let label = best.label
            let name = best.toolName
            let src = label.lowercased().hasPrefix(needle) ? label : name
            return GhostSuggestion(suffix: String(src.dropFirst(query.count)), kind: .match)
        }

        if ActionSearch.looksLikeNaturalLanguage(query) || matches.isEmpty {
            return GhostSuggestion(suffix: " · 用 AI 创建工具…", kind: .aiCreate)
        }
        return nil
    }
}
