import Foundation

// MARK: - Envelope / events

public struct IPCResponseEnvelope<T: Decodable>: Decodable {
    public let id: String?
    public let ok: Bool
    public let result: T?
    public let error: String?
    public let code: String?
}

public struct EventFrame: Decodable, @unchecked Sendable {
    public let event: String
    public let payload: AnyCodable?
    public let seq: UInt64

    public init(event: String, payload: AnyCodable? = nil, seq: UInt64) {
        self.event = event
        self.payload = payload
        self.seq = seq
    }
}

/// Lightweight JSON value for event payloads / unknown trees.
public struct AnyCodable: Decodable {
    public let value: Any

    public init(_ value: Any) { self.value = value }

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() {
            value = NSNull()
        } else if let b = try? c.decode(Bool.self) {
            value = b
        } else if let i = try? c.decode(Int64.self) {
            value = i
        } else if let d = try? c.decode(Double.self) {
            value = d
        } else if let s = try? c.decode(String.self) {
            value = s
        } else if let arr = try? c.decode([AnyCodable].self) {
            value = arr.map(\.value)
        } else if let dict = try? c.decode([String: AnyCodable].self) {
            value = dict.mapValues(\.value)
        } else {
            throw DecodingError.dataCorruptedError(in: c, debugDescription: "Unsupported JSON")
        }
    }
}

// MARK: - Ping / shortcuts / theme

public struct PingResult: Decodable, Equatable {
    public let service: String
    public let version: String?
    public let protocolVersion: Int?
    public let pid: UInt32?

    enum CodingKeys: String, CodingKey {
        case service, version, pid
        case protocolVersion = "protocol"
    }
}

public struct ShortcutStatus: Decodable, Equatable {
    public let accelerator: String?
    public let display: String
    public let `default`: String
    public let enabled: Bool
}

public enum ThemePreference: String, Codable, Equatable {
    case followSystem = "follow_system"
    case light
    case dark
}

public struct ThemeStatus: Decodable, Equatable {
    public let preference: ThemePreference
    public let preferenceId: String

    enum CodingKeys: String, CodingKey {
        case preference
        case preferenceId
    }
}

// MARK: - Tools / actions / status (snake_case from daemon)

public struct ActionView: Decodable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let model: String?
    public let confirm: Bool
    public let requiresConfirm: Bool

    enum CodingKeys: String, CodingKey {
        case id, label, model, confirm
        case requiresConfirm = "requires_confirm"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = try c.decode(String.self, forKey: .label)
        model = try c.decodeIfPresent(String.self, forKey: .model)
        confirm = try c.decodeIfPresent(Bool.self, forKey: .confirm) ?? false
        requiresConfirm = try c.decodeIfPresent(Bool.self, forKey: .requiresConfirm) ?? false
    }
}

public struct ModelListing: Decodable, Equatable, Identifiable {
    public let id: String
    public let model: String
    public let label: String
    public let modelDir: String
    public let available: Bool
    public let hasMmproj: Bool
    public let hasDraft: Bool
    public let active: Bool
    public let mmproj: String?
    public let draftModel: String?

    enum CodingKeys: String, CodingKey {
        case id, model, label, available, active, mmproj
        case modelDir = "model_dir"
        case hasMmproj = "has_mmproj"
        case hasDraft = "has_draft"
        case draftModel = "draft_model"
    }
}

public enum StatusKind: String, Codable, Equatable {
    case running
    case stopped
    case unknown
}

public struct ToolRuntimeStatus: Decodable, Equatable {
    public let toolId: String
    public let kind: StatusKind
    public let label: String
    public let detail: String?
    public let model: String?
    public let weightsReleased: Bool

    enum CodingKeys: String, CodingKey {
        case kind, label, detail, model
        case toolId = "tool_id"
        case weightsReleased = "weights_released"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        toolId = try c.decode(String.self, forKey: .toolId)
        kind = try c.decode(StatusKind.self, forKey: .kind)
        label = try c.decode(String.self, forKey: .label)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        model = try c.decodeIfPresent(String.self, forKey: .model)
        weightsReleased = try c.decodeIfPresent(Bool.self, forKey: .weightsReleased) ?? false
    }
}

public struct ToolView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let group: String?
    public let icon: String?
    public let iconUrl: String?
    public let iconGlyph: String?
    public let toolType: String
    public let actions: [ActionView]
    public let models: [ModelListing]
    public let modelsHint: String?
    public let logPath: String?
    public let status: ToolRuntimeStatus
    public let busy: Bool
    public let pinned: Bool
    public let pinIndex: Int?
    public let usageScore: Double
    public let runtime: String?
    public let permissions: [String]
    public let dangerousPermissions: Bool
    public let permissionsAcked: Bool
    public let source: String
    public let description: String?
    public let keywords: [String]
    public let aliases: [String]
    public let editable: Bool

    enum CodingKeys: String, CodingKey {
        case id, name, group, icon, actions, models, status, busy, pinned, runtime, permissions, source, description, keywords, aliases, editable
        case iconUrl = "icon_url"
        case iconGlyph = "icon_glyph"
        case toolType = "type"
        case modelsHint = "models_hint"
        case logPath = "log_path"
        case pinIndex = "pin_index"
        case usageScore = "usage_score"
        case dangerousPermissions = "dangerous_permissions"
        case permissionsAcked = "permissions_acked"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        group = try c.decodeIfPresent(String.self, forKey: .group)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        iconUrl = try c.decodeIfPresent(String.self, forKey: .iconUrl)
        iconGlyph = try c.decodeIfPresent(String.self, forKey: .iconGlyph)
        toolType = try c.decode(String.self, forKey: .toolType)
        actions = try c.decodeIfPresent([ActionView].self, forKey: .actions) ?? []
        models = try c.decodeIfPresent([ModelListing].self, forKey: .models) ?? []
        modelsHint = try c.decodeIfPresent(String.self, forKey: .modelsHint)
        logPath = try c.decodeIfPresent(String.self, forKey: .logPath)
        status = try c.decode(ToolRuntimeStatus.self, forKey: .status)
        busy = try c.decodeIfPresent(Bool.self, forKey: .busy) ?? false
        pinned = try c.decodeIfPresent(Bool.self, forKey: .pinned) ?? false
        pinIndex = try c.decodeIfPresent(Int.self, forKey: .pinIndex)
        usageScore = try c.decodeIfPresent(Double.self, forKey: .usageScore) ?? 0
        runtime = try c.decodeIfPresent(String.self, forKey: .runtime)
        permissions = try c.decodeIfPresent([String].self, forKey: .permissions) ?? []
        dangerousPermissions = try c.decodeIfPresent(Bool.self, forKey: .dangerousPermissions) ?? false
        permissionsAcked = try c.decodeIfPresent(Bool.self, forKey: .permissionsAcked) ?? false
        source = try c.decodeIfPresent(String.self, forKey: .source) ?? ""
        description = try c.decodeIfPresent(String.self, forKey: .description)
        keywords = try c.decodeIfPresent([String].self, forKey: .keywords) ?? []
        aliases = try c.decodeIfPresent([String].self, forKey: .aliases) ?? []
        editable = try c.decodeIfPresent(Bool.self, forKey: .editable) ?? false
    }
}

// MARK: - Search (camelCase)

public enum MatchKind: String, Codable, Equatable {
    case exact, prefix, substring, fuzzy
}

public struct SearchHit: Decodable, Equatable, Identifiable {
    public let toolId: String
    public let toolName: String
    public let actionId: String
    public let modelId: String?
    public let label: String
    public let score: Double
    public let matchKind: MatchKind

    public var id: String { "\(toolId):\(actionId):\(modelId ?? "")" }

    enum CodingKeys: String, CodingKey {
        case toolId, toolName, actionId, modelId, label, score, matchKind
    }
}

public struct SuggestionCandidate: Decodable, Equatable {
    public let kind: String
    public let toolId: String?
    public let actionId: String?
    public let modelId: String?
    public let label: String
    public let reason: String?
    public let confidence: Double?
    public let source: String?
}

public struct ActionResult: Decodable, Equatable {
    public let toolId: String
    public let actionId: String
    public let ok: Bool
    public let message: String

    enum CodingKeys: String, CodingKey {
        case ok, message
        case toolId = "tool_id"
        case actionId = "action_id"
    }
}

// MARK: - Paths / deps / splash (mixed)

public struct PathResolution: Decodable, Equatable {
    public let value: String?
    public let source: String
}

public struct SplashConfigView: Decodable, Equatable {
    public let splashModelsRoot: PathResolution
    public let splashDraftRoot: PathResolution
    public let yamlModelsRoot: String?
    public let yamlDraftRoot: String?
    public let prefsPath: String
    public let binary: String?
    public let binaryFound: Bool

    enum CodingKeys: String, CodingKey {
        case splashModelsRoot = "splash_models_root"
        case splashDraftRoot = "splash_draft_root"
        case yamlModelsRoot = "yaml_models_root"
        case yamlDraftRoot = "yaml_draft_root"
        case prefsPath = "prefs_path"
        case binary
        case binaryFound = "binary_found"
    }
}

public struct BinaryProbe: Decodable, Equatable {
    public let found: Bool
    public let path: String?
    public let version: String?
}

public struct HostPlatform: Decodable, Equatable {
    public let os: String
    public let arch: String
    public let osVersion: String?
    public let splashBrewSupported: Bool
    public let splashBrewBlocker: String?

    enum CodingKeys: String, CodingKey {
        case os, arch
        case osVersion
        case splashBrewSupported
        case splashBrewBlocker
    }
}

public struct DepsStatus: Decodable, Equatable {
    public let splash: BinaryProbe
    public let brew: BinaryProbe
    public let node: BinaryProbe
    public let deno: BinaryProbe
    public let brewInstallUrl: String
    public let brewInstallCmd: String
    public let splashInstallCmd: String
    public let nodeInstallCmd: String
    public let denoInstallCmd: String
    public let platform: HostPlatform

    enum CodingKeys: String, CodingKey {
        case splash, brew, node, deno, platform
        case brewInstallUrl = "brew_install_url"
        case brewInstallCmd = "brew_install_cmd"
        case splashInstallCmd = "splash_install_cmd"
        case nodeInstallCmd = "node_install_cmd"
        case denoInstallCmd = "deno_install_cmd"
    }
}

public struct ToolsDirsView: Decodable, Equatable {
    public let builtinDir: String
    public let dataDir: String
    public let dataExists: Bool
    public let userDir: String
    public let userDirDisplay: String
    public let userDirSource: String
    public let userExists: Bool
    public let homeDir: String
    public let homeDirDisplay: String
    public let homeExists: Bool
    public let overrideDir: String?
    public let overrideOnly: Bool
    public let priority: String

    enum CodingKeys: String, CodingKey {
        case builtinDir, dataDir, dataExists, userDir, userDirDisplay, userDirSource, userExists
        case homeDir, homeDirDisplay, homeExists, overrideDir, overrideOnly, priority
    }
}

// MARK: - Creator placeholders

public struct CreatorBootstrap: Decodable, Equatable {
    public let providers: [ProviderStatus]
    public let defaultProvider: String
    public let examplePrompts: [String]
    public let defaultTimeoutSecs: UInt64
    public let creatorShortcutDefault: String

    enum CodingKeys: String, CodingKey {
        case providers
        case defaultProvider
        case examplePrompts
        case defaultTimeoutSecs
        case creatorShortcutDefault
    }
}

public struct ProviderStatus: Decodable, Equatable {
    public let id: String
    public let available: Bool?
    public let label: String?
}

public struct CreatorDraftView: Decodable, Equatable {
    public let id: String
    public let provider: String
    public let prompt: String
    public let phase: String
    public let draftDir: String

    enum CodingKeys: String, CodingKey {
        case id, provider, prompt, phase
        case draftDir
    }
}

// MARK: - Runtime helpers

public struct RuntimeInfo: Decodable, Equatable {
    public let pid: Int?
    public let socket: String?
    public let startedAt: UInt64?

    enum CodingKeys: String, CodingKey {
        case pid, socket
        case startedAt = "started_at"
    }
}

public enum QuickbarPaths {
    public static func dataDir(env: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        if let raw = env["QUICKBAR_DATA"], !raw.isEmpty {
            return URL(fileURLWithPath: raw, isDirectory: true)
        }
        let home = FileManager.default.homeDirectoryForCurrentUser
        return home
            .appendingPathComponent("Library/Application Support/com.quickbar.app", isDirectory: true)
    }

    public static func socketPath(env: [String: String] = ProcessInfo.processInfo.environment) -> String {
        dataDir(env: env).appendingPathComponent("quickbar.sock").path
    }

    public static func runtimePath(env: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        dataDir(env: env).appendingPathComponent("runtime.json")
    }
}
