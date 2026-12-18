import Foundation

/// Agent AI permission modes (Orca-style). Applies to AI-initiated capability calls.
public enum AgentPermissionMode: String, Codable, Equatable, CaseIterable, Sendable {
    case ask
    case auto
    case fullAccess = "full-access"
    case own

    public var label: String {
        switch self {
        case .ask: return "请求批准"
        case .auto: return "替我批准"
        case .fullAccess: return "完全访问"
        case .own: return "各智能体自己的设置"
        }
    }

    /// Per-provider override picker (includes "使用自己的设置").
    public var providerOverrideLabel: String {
        switch self {
        case .own: return "使用自己的设置"
        default: return label
        }
    }

    public static let globalOptions: [AgentPermissionMode] = [.ask, .auto, .fullAccess, .own]
    public static let providerOverrideOptions: [AgentPermissionMode] = [.own, .ask, .auto, .fullAccess]

    public static func parse(_ raw: String?) -> AgentPermissionMode? {
        guard let raw else { return nil }
        let t = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        switch t {
        case "ask", "request", "approve": return .ask
        case "auto", "allow": return .auto
        case "full-access", "full_access", "fullaccess", "full": return .fullAccess
        case "own", "per-agent", "per_agent", "custom": return .own
        default: return nil
        }
    }

    /// Effective mode for a provider given global default + override map.
    public static func effective(
        defaultMode: AgentPermissionMode,
        providerId: String,
        overrides: [String: AgentPermissionMode]
    ) -> AgentPermissionMode {
        if defaultMode != .own { return defaultMode }
        let override = overrides[providerId] ?? .own
        return override == .own ? .ask : override
    }
}

public struct AgentPermissionsView: Decodable, Equatable, Sendable {
    public let defaultMode: AgentPermissionMode
    public let overrides: [String: AgentPermissionMode]

    public init(
        defaultMode: AgentPermissionMode = .ask,
        overrides: [String: AgentPermissionMode] = [:]
    ) {
        self.defaultMode = defaultMode
        self.overrides = overrides
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let rawDefault = try c.decodeIfPresent(String.self, forKey: .defaultMode)
            ?? c.decodeIfPresent(String.self, forKey: .default_mode)
            ?? "ask"
        defaultMode = AgentPermissionMode.parse(rawDefault) ?? .ask

        var parsed: [String: AgentPermissionMode] = [:]
        if let map = try c.decodeIfPresent([String: String].self, forKey: .overrides) {
            for (k, v) in map {
                if let mode = AgentPermissionMode.parse(v) {
                    parsed[k] = mode
                }
            }
        }
        overrides = parsed
    }

    private enum CodingKeys: String, CodingKey {
        case defaultMode, overrides
        case default_mode
    }

    public func setParams(
        defaultMode: AgentPermissionMode? = nil,
        overrides: [String: AgentPermissionMode]? = nil
    ) -> [String: Any] {
        var params: [String: Any] = [:]
        if let defaultMode {
            params["defaultMode"] = defaultMode.rawValue
        }
        if let overrides {
            params["overrides"] = Dictionary(uniqueKeysWithValues: overrides.map { ($0.key, $0.value.rawValue) })
        }
        return params
    }
}

public enum AgentPermissionsLogic {
    public static let sectionFootnote =
        "控制 AI 发起的能力调用是否需要确认。你手动点工具 / CLI 不受此策略影响。"

    public static let ownModeEmphasis =
        "已选择「各智能体自己的设置」：请为每个 Provider 单独配置权限覆盖。"

    public static func validateMode(_ raw: String) -> Bool {
        AgentPermissionMode.parse(raw) != nil
    }

    public static func mergeOverrides(
        existing: [String: AgentPermissionMode],
        providerId: String,
        mode: AgentPermissionMode
    ) -> [String: AgentPermissionMode] {
        var next = existing
        next[providerId] = mode
        return next
    }
}
