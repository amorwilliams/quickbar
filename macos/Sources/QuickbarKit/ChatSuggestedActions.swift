import Foundation

/// Parsed ` ```quickbar-actions ` fenced block from an assistant reply.
public enum ChatSuggestedActions {
    public enum Kind: String, Equatable, Sendable {
        case runTool = "run_tool"
        case createAutomation = "create_automation"
    }

    public struct Action: Equatable, Identifiable, Sendable {
        public let kind: Kind
        public let label: String
        public let toolId: String?
        public let actionId: String?
        public let prompt: String?

        public var id: String {
            "\(kind.rawValue):\(toolId ?? ""):\(actionId ?? ""):\(label):\(prompt ?? "")"
        }

        public init(
            kind: Kind,
            label: String,
            toolId: String? = nil,
            actionId: String? = nil,
            prompt: String? = nil
        ) {
            self.kind = kind
            self.label = label
            self.toolId = toolId
            self.actionId = actionId
            self.prompt = prompt
        }
    }

    public struct ParseResult: Equatable, Sendable {
        public let displayText: String
        public let actions: [Action]

        public init(displayText: String, actions: [Action]) {
            self.displayText = displayText
            self.actions = actions
        }
    }

    /// Strip fenced `quickbar-actions` blocks from content and parse known kinds.
    /// Tolerant: incomplete fences leave text as-is; invalid/unknown kinds are ignored.
    public static func parse(_ content: String) -> ParseResult {
        guard let extracted = extractFence(from: content) else {
            return ParseResult(displayText: content, actions: [])
        }
        let actions = decodeActions(from: extracted.body)
        return ParseResult(displayText: extracted.stripped, actions: actions)
    }

    /// Display text for a chat row (thinking placeholder still applied by ChatBubbleLayout).
    public static func displayText(
        for message: ChatMessageView,
        streaming: Bool,
        isLast: Bool
    ) -> String {
        let raw = ChatBubbleLayout.displayContent(for: message, streaming: streaming, isLast: isLast)
        if streaming, isLast, message.role == "assistant", fenceLooksIncomplete(raw) {
            // Hide a partial fence while streaming so JSON never flashes.
            if let open = raw.range(of: "```quickbar-actions", options: .caseInsensitive) {
                return String(raw[..<open.lowerBound])
                    .trimmingCharacters(in: .whitespacesAndNewlines)
            }
        }
        return parse(raw).displayText
    }

    public static func actions(for message: ChatMessageView) -> [Action] {
        guard message.role == "assistant" else { return [] }
        return parse(message.content).actions
    }

    // MARK: - Internals

    private struct FenceExtract {
        let stripped: String
        let body: String
    }

    private static func fenceLooksIncomplete(_ content: String) -> Bool {
        guard let open = content.range(of: "```quickbar-actions", options: .caseInsensitive) else {
            return false
        }
        let after = content[open.upperBound...]
        return after.range(of: "```") == nil
    }

    private static func extractFence(from content: String) -> FenceExtract? {
        var remaining = content[...]
        var found: FenceExtract?
        while let open = remaining.range(of: "```quickbar-actions", options: .caseInsensitive) {
            let before = remaining[..<open.lowerBound]
            var afterOpen = remaining[open.upperBound...]
            // Optional language tag trailing whitespace / newline.
            if let nl = afterOpen.firstIndex(of: "\n") {
                afterOpen = afterOpen[afterOpen.index(after: nl)...]
            } else {
                // Unclosed fence — leave content untouched.
                return found
            }
            guard let close = afterOpen.range(of: "```") else {
                return found
            }
            let body = String(afterOpen[..<close.lowerBound])
                .trimmingCharacters(in: .whitespacesAndNewlines)
            let afterClose = afterOpen[close.upperBound...]
            let stripped = (String(before) + String(afterClose))
                .trimmingCharacters(in: .whitespacesAndNewlines)
            found = FenceExtract(stripped: stripped, body: body)
            remaining = afterClose
        }
        return found
    }

    private static func decodeActions(from body: String) -> [Action] {
        let trimmed = body.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty,
              let data = trimmed.data(using: .utf8),
              let raw = try? JSONSerialization.jsonObject(with: data)
        else { return [] }

        let items: [[String: Any]]
        if let arr = raw as? [[String: Any]] {
            items = arr
        } else if let arr = raw as? [Any] {
            items = arr.compactMap { $0 as? [String: Any] }
        } else if let one = raw as? [String: Any] {
            items = [one]
        } else {
            return []
        }

        return items.compactMap { dict in
            let kindRaw = ((dict["kind"] as? String) ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            guard let kind = Kind(rawValue: kindRaw) else { return nil }
            let label = ((dict["label"] as? String) ?? "")
                .trimmingCharacters(in: .whitespacesAndNewlines)
            guard !label.isEmpty else { return nil }
            let toolId = stringValue(dict["toolId"] ?? dict["tool_id"])
            let actionId = stringValue(dict["actionId"] ?? dict["action_id"])
            let prompt = stringValue(dict["prompt"])
            if kind == .runTool, (toolId ?? "").isEmpty || (actionId ?? "").isEmpty {
                return nil
            }
            if kind == .createAutomation, (prompt ?? "").isEmpty {
                return nil
            }
            return Action(
                kind: kind,
                label: label,
                toolId: toolId,
                actionId: actionId,
                prompt: prompt
            )
        }
    }

    private static func stringValue(_ value: Any?) -> String? {
        guard let s = value as? String else { return nil }
        let t = s.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty ? nil : t
    }
}
