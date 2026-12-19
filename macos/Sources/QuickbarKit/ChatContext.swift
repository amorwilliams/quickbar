import Foundation

/// Capability summary entry from `chat_context` IPC.
public struct ChatCapabilityActionView: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let label: String

    public init(id: String, label: String) {
        self.id = id
        self.label = label
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? id
    }

    private enum CodingKeys: String, CodingKey { case id, label }
}

public struct ChatCapabilityView: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let name: String
    public let actions: [ChatCapabilityActionView]

    public init(id: String, name: String, actions: [ChatCapabilityActionView] = []) {
        self.id = id
        self.name = name
        self.actions = actions
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        actions = try c.decodeIfPresent([ChatCapabilityActionView].self, forKey: .actions) ?? []
    }

    private enum CodingKeys: String, CodingKey { case id, name, actions }
}

/// Response of `chat_context` — system prompt + capability catalog for Pi chat.
public struct ChatContextView: Decodable, Equatable, Sendable {
    public let systemPrompt: String
    public let nowMs: UInt64?
    public let timezone: String?
    public let capabilities: [ChatCapabilityView]
    /// Chat module reasoning effort (`default` / `low` / `medium` / `high` …).
    public let effort: String

    public init(
        systemPrompt: String,
        nowMs: UInt64? = nil,
        timezone: String? = nil,
        capabilities: [ChatCapabilityView] = [],
        effort: String = "default"
    ) {
        self.systemPrompt = systemPrompt
        self.nowMs = nowMs
        self.timezone = timezone
        self.capabilities = capabilities
        self.effort = effort
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        systemPrompt = try c.decodeIfPresent(String.self, forKey: .systemPrompt)
            ?? c.decodeIfPresent(String.self, forKey: .system_prompt)
            ?? ChatContextView.fallbackSystemPrompt
        nowMs = try c.decodeIfPresent(UInt64.self, forKey: .nowMs)
            ?? c.decodeIfPresent(UInt64.self, forKey: .now_ms)
        timezone = try c.decodeIfPresent(String.self, forKey: .timezone)
        capabilities = try c.decodeIfPresent([ChatCapabilityView].self, forKey: .capabilities) ?? []
        effort = try c.decodeIfPresent(String.self, forKey: .effort) ?? "default"
    }

    private enum CodingKeys: String, CodingKey {
        case systemPrompt, nowMs, timezone, capabilities, effort
        case system_prompt, now_ms
    }

    /// Local fallback when daemon omits systemPrompt / IPC fails.
    public static let fallbackSystemPrompt = """
    你是 Quickbar 助手。根据用户问题作答；不要声称已执行动作。\
    若建议运行工具或创建自动化，在回复末尾附一个 ```quickbar-actions JSON 数组 fenced block。\
    只能引用真实存在的 toolId/actionId。不要直接调用 shell 或工具。
    """

    public static var fallback: ChatContextView {
        ChatContextView(systemPrompt: fallbackSystemPrompt)
    }

    /// Whether the prompt likely includes a real capability catalog (for tests).
    public func mentionsCapability(id: String) -> Bool {
        let needle = id.lowercased()
        if systemPrompt.lowercased().contains(needle) { return true }
        return capabilities.contains { $0.id.lowercased() == needle }
    }
}
