import Foundation

/// Chat event-log helpers: decode fallback, transcript rows, suggestion-card payloads.
public enum ChatEventLog {
    /// Display truncation for compact tool rows (Character count).
    public static let lineCharacterLimit = 80

    public static let knownKinds: Set<String> = [
        "message", "tool_call", "tool_result", "error", "meta",
    ]

    public struct LineText: Equatable, Sendable {
        public let display: String
        public let full: String
        public let truncated: Bool

        public init(display: String, full: String, truncated: Bool) {
            self.display = display
            self.full = full
            self.truncated = truncated
        }
    }

    public enum VisibleKind: Equatable, Sendable {
        case message
        case toolCall
        case toolResult(ok: Bool)
        case error
        case meta
    }

    public struct VisibleRow: Equatable {
        public let item: ChatEventItemView
        public let kind: VisibleKind
        public let line: LineText
        public let message: ChatMessageView?

        public init(
            item: ChatEventItemView,
            kind: VisibleKind,
            line: LineText,
            message: ChatMessageView? = nil
        ) {
            self.item = item
            self.kind = kind
            self.line = line
            self.message = message
        }
    }

    // MARK: - Session → items / messages

    /// Prefer `items` when the server sent that field; otherwise project `messages`.
    public static func resolvedItems(from session: ChatSessionView) -> [ChatEventItemView] {
        if session.itemsFieldPresent {
            if session.items.isEmpty, !session.messages.isEmpty {
                return items(fromMessages: session.messages)
            }
            return session.items
        }
        return items(fromMessages: session.messages)
    }

    public static func items(fromMessages messages: [ChatMessageView]) -> [ChatEventItemView] {
        messages.enumerated().map { index, msg in
            ChatEventItemView(
                ordinal: index,
                kind: "message",
                role: msg.role,
                content: msg.content,
                createdAt: msg.createdAt,
                ordinalPresent: false
            )
        }
    }

    public static func messages(from items: [ChatEventItemView]) -> [ChatMessageView] {
        items.compactMap { item in
            guard item.kind == "message" else { return nil }
            return ChatMessageView(
                role: item.role ?? "user",
                content: item.content ?? "",
                createdAt: item.createdAt
            )
        }
    }

    /// After `chat_show`: items win when present; otherwise keep local non-message events.
    public static func reconcile(
        session: ChatSessionView,
        localItems: [ChatEventItemView]
    ) -> [ChatEventItemView] {
        if session.itemsFieldPresent, !(session.items.isEmpty && !session.messages.isEmpty) {
            return session.items
        }
        let extras = localItems.filter { $0.kind != "message" && $0.kind != "meta" }
        return items(fromMessages: session.messages) + extras
    }

    public static func visibleRows(from items: [ChatEventItemView]) -> [VisibleRow] {
        var rows: [VisibleRow] = []
        var pendingMeta: [ChatEventItemView] = []

        func flushMeta() {
            guard !pendingMeta.isEmpty else { return }
            rows.append(metaVisibleRow(from: pendingMeta))
            pendingMeta.removeAll(keepingCapacity: true)
        }

        for item in items {
            if item.kind == "meta" {
                pendingMeta.append(item)
                continue
            }
            guard let row = visibleRow(for: item) else { continue }
            // Consecutive metas (nothing visible in between) collapse to one line.
            flushMeta()
            rows.append(row)
        }
        flushMeta()
        return rows
    }

    public static func visibleRow(for item: ChatEventItemView) -> VisibleRow? {
        switch item.kind {
        case "message":
            let msg = ChatMessageView(
                role: item.role ?? "assistant",
                content: item.content ?? "",
                createdAt: item.createdAt
            )
            let text = msg.content
            return VisibleRow(
                item: item,
                kind: .message,
                line: LineText(display: text, full: text, truncated: false),
                message: msg
            )
        case "tool_call":
            return VisibleRow(item: item, kind: .toolCall, line: toolCallLine(for: item))
        case "tool_result":
            let ok = item.payloadBool("ok") ?? true
            return VisibleRow(item: item, kind: .toolResult(ok: ok), line: toolResultLine(for: item, ok: ok))
        case "error":
            return VisibleRow(item: item, kind: .error, line: errorLine(for: item))
        case "meta":
            return metaVisibleRow(from: [item])
        default:
            // Unknown kinds are ignored (forward compatible).
            return nil
        }
    }

    /// Combined model / effort from a run of consecutive `meta` events.
    public static func mergedMetaFields(
        from items: [ChatEventItemView]
    ) -> (model: String?, effort: String?) {
        var model: String?
        var effort: String?
        for item in items where item.kind == "meta" {
            if let next = item.payloadString("model") { model = next }
            if let next = item.payloadString("effort") { effort = next }
        }
        return (model, effort)
    }

    public static func metaLineCopy(model: String?, effort: String?) -> String {
        let m = nonEmpty(model)
        let e = nonEmpty(effort)
        switch (m, e) {
        case let (model?, effort?):
            return "模型/强度已切换：\(model) · \(effort)"
        case let (model?, nil):
            return "模型/强度已切换：\(model)"
        case let (nil, effort?):
            return "模型/强度已切换：\(effort)"
        default:
            return "模型/强度已切换"
        }
    }

    public static func metaLine(for items: [ChatEventItemView]) -> LineText {
        let fields = mergedMetaFields(from: items)
        let text = metaLineCopy(model: fields.model, effort: fields.effort)
        return LineText(display: text, full: text, truncated: false)
    }

    private static func metaVisibleRow(from items: [ChatEventItemView]) -> VisibleRow {
        let last = items.last ?? ChatEventItemView(ordinal: 0, kind: "meta", createdAt: 0)
        return VisibleRow(item: last, kind: .meta, line: metaLine(for: items))
    }

    // MARK: - Line copy

    public static func toolCallLine(for item: ChatEventItemView) -> LineText {
        let label = item.payloadString("label")
            ?? nonEmpty(item.content)
            ?? fallbackToolLabel(item)
        return truncate("▸ \(label)")
    }

    public static func toolResultLine(for item: ChatEventItemView, ok: Bool? = nil) -> LineText {
        let succeeded = ok ?? item.payloadBool("ok") ?? true
        if succeeded {
            let summary = item.payloadString("summary")
                ?? nonEmpty(item.content)
                ?? "完成"
            var line = "✓ \(summary)"
            if let ms = item.payloadInt("durationMs") {
                line += "  \(ms)ms"
            }
            return truncate(line)
        }
        let reason = item.payloadString("error")
            ?? nonEmpty(item.content)
            ?? "执行失败"
        return truncate("✗ \(reason)")
    }

    public static func errorLine(for item: ChatEventItemView) -> LineText {
        let raw = nonEmpty(item.content) ?? "聊天失败"
        let mapped = ChatErrorMapper.map(message: raw, provider: .pi).displayText
        let text = mapped.hasPrefix("⚠️") ? mapped : "⚠️ \(mapped)"
        return LineText(display: text, full: text, truncated: false)
    }

    public static func truncate(_ text: String, limit: Int = lineCharacterLimit) -> LineText {
        guard limit > 1, text.count > limit else {
            return LineText(display: text, full: text, truncated: false)
        }
        let idx = text.index(text.startIndex, offsetBy: limit - 1)
        return LineText(display: String(text[..<idx]) + "…", full: text, truncated: true)
    }

    public static func exportedVisibleLines(from items: [ChatEventItemView]) -> [String] {
        visibleRows(from: items).map(\.line.display)
    }

    // MARK: - Optimistic transcript sync

    public static func appendOptimisticMessages(
        to items: inout [ChatEventItemView],
        text: String,
        now: UInt64
    ) {
        let base = (items.last?.ordinal ?? -1) + 1
        items.append(
            ChatEventItemView(ordinal: base, kind: "message", role: "user", content: text, createdAt: now)
        )
        items.append(
            ChatEventItemView(ordinal: base + 1, kind: "message", role: "assistant", content: "", createdAt: now)
        )
    }

    public static func updateLastAssistantContent(
        in items: inout [ChatEventItemView],
        content: String
    ) {
        guard let idx = items.lastIndex(where: { $0.kind == "message" && ($0.role ?? "") == "assistant" })
        else { return }
        let prev = items[idx]
        items[idx] = ChatEventItemView(
            ordinal: prev.ordinal,
            kind: prev.kind,
            role: prev.role,
            content: content,
            payload: prev.payload,
            createdAt: prev.createdAt,
            ordinalPresent: prev.ordinalPresent
        )
    }

    public static func retainUserDropEmptyAssistant(items: inout [ChatEventItemView]) {
        guard let last = items.last else { return }
        if last.kind == "message",
           last.role == "assistant",
           (last.content ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        {
            items.removeLast()
        }
    }

    public static func dropLastAssistantMessages(items: inout [ChatEventItemView]) {
        while let last = items.last, last.kind == "message", last.role == "assistant" {
            items.removeLast()
        }
        if items.last?.kind == "message", items.last?.role == "user" {
            items.removeLast()
        }
    }

    public static func keepSuffixForIdleSplit(items: inout [ChatEventItemView]) {
        if items.count >= 2 {
            items = Array(items.suffix(2))
        }
    }

    // MARK: - chat_log_event params (suggestion cards)

    public static func toolCallPayload(
        toolId: String,
        actionId: String,
        label: String
    ) -> [String: Any] {
        [
            "toolId": toolId,
            "actionId": actionId,
            "label": label,
        ]
    }

    public static func toolResultPayload(
        toolId: String,
        actionId: String,
        ok: Bool,
        summary: String? = nil,
        error: String? = nil,
        durationMs: Int
    ) -> [String: Any] {
        var payload: [String: Any] = [
            "toolId": toolId,
            "actionId": actionId,
            "ok": ok,
            "durationMs": durationMs,
        ]
        if ok {
            payload["summary"] = summary ?? ""
        } else {
            payload["error"] = error ?? "执行失败"
        }
        return payload
    }

    public static func logEventParams(
        sessionId: String,
        kind: String,
        content: String? = nil,
        payload: [String: Any]
    ) -> [String: Any] {
        var params: [String: Any] = [
            "id": sessionId,
            "kind": kind,
            "payload": payload,
        ]
        params["role"] = NSNull()
        if let content {
            params["content"] = content
        } else {
            params["content"] = NSNull()
        }
        return params
    }

    public static func localEventItem(
        after items: [ChatEventItemView],
        kind: String,
        content: String? = nil,
        payload: [String: Any],
        createdAt: UInt64
    ) -> ChatEventItemView {
        ChatEventItemView(
            ordinal: (items.last?.ordinal ?? -1) + 1,
            kind: kind,
            content: content,
            payload: payload,
            createdAt: createdAt
        )
    }

    // MARK: - JSON scalars

    public static func stringValue(_ value: Any?) -> String? {
        if let s = value as? String {
            let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
            return t.isEmpty ? nil : t
        }
        if let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() {
            return n.stringValue
        }
        return nil
    }

    public static func boolValue(_ value: Any?) -> Bool? {
        if let b = value as? Bool { return b }
        if let n = value as? NSNumber, CFGetTypeID(n) == CFBooleanGetTypeID() {
            return n.boolValue
        }
        if let s = value as? String {
            switch s.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
            case "true", "1", "yes": return true
            case "false", "0", "no": return false
            default: return nil
            }
        }
        return nil
    }

    public static func intValue(_ value: Any?) -> Int? {
        if let i = value as? Int { return i }
        if let i = value as? Int64 { return Int(i) }
        if let n = value as? NSNumber, CFGetTypeID(n) != CFBooleanGetTypeID() {
            return n.intValue
        }
        if let s = value as? String, let i = Int(s.trimmingCharacters(in: .whitespacesAndNewlines)) {
            return i
        }
        return nil
    }

    private static func nonEmpty(_ value: String?) -> String? {
        guard let value else { return nil }
        let t = value.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty ? nil : t
    }

    private static func fallbackToolLabel(_ item: ChatEventItemView) -> String {
        let tool = item.payloadString("toolId") ?? ""
        let action = item.payloadString("actionId") ?? ""
        if !tool.isEmpty, !action.isEmpty { return "\(tool) / \(action)" }
        if !tool.isEmpty { return tool }
        return "工具调用"
    }
}
