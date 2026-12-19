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

    public init(
        kind: String,
        toolId: String? = nil,
        actionId: String? = nil,
        modelId: String? = nil,
        label: String,
        reason: String? = nil,
        confidence: Double? = nil,
        source: String? = nil
    ) {
        self.kind = kind
        self.toolId = toolId
        self.actionId = actionId
        self.modelId = modelId
        self.label = label
        self.reason = reason
        self.confidence = confidence
        self.source = source
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        toolId = try c.decodeIfPresent(String.self, forKey: .toolId)
            ?? c.decodeIfPresent(String.self, forKey: .tool_id)
        actionId = try c.decodeIfPresent(String.self, forKey: .actionId)
            ?? c.decodeIfPresent(String.self, forKey: .action_id)
        modelId = try c.decodeIfPresent(String.self, forKey: .modelId)
            ?? c.decodeIfPresent(String.self, forKey: .model_id)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? ""
        reason = try c.decodeIfPresent(String.self, forKey: .reason)
        confidence = try c.decodeIfPresent(Double.self, forKey: .confidence)
        source = try c.decodeIfPresent(String.self, forKey: .source)
    }

    private enum CodingKeys: String, CodingKey {
        case kind, label, reason, confidence, source
        case toolId, actionId, modelId
        case tool_id, action_id, model_id
    }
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

/// `prefs` IPC: data directory and preferences.json path.
public struct PrefsInfoView: Decodable, Equatable, Sendable {
    public let dataDir: String
    public let prefs: String

    public init(dataDir: String, prefs: String) {
        self.dataDir = dataDir
        self.prefs = prefs
    }

    enum CodingKeys: String, CodingKey {
        case dataDir = "data_dir"
        case prefs
        case dataDirCamel = "dataDir"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        dataDir = try c.decodeIfPresent(String.self, forKey: .dataDir)
            ?? c.decodeIfPresent(String.self, forKey: .dataDirCamel)
            ?? ""
        prefs = try c.decodeIfPresent(String.self, forKey: .prefs) ?? ""
    }
}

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
        case brewInstallUrl
        case brewInstallCmd
        case splashInstallCmd
        case nodeInstallCmd
        case denoInstallCmd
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

// MARK: - Audit / history

public struct AuditRecord: Decodable, Equatable, Identifiable {
    public let tsStart: UInt64
    public let tsEnd: UInt64
    public let durationMs: UInt64
    public let source: String
    public let toolId: String
    public let actionId: String
    public let model: String?
    public let outcome: String
    public let error: String?
    public let message: String?
    public let requiresConfirm: Bool
    public let confirmed: Bool

    public var id: String { "\(tsStart):\(toolId):\(actionId):\(tsEnd)" }
    public var ok: Bool { outcome == "ok" }

    enum CodingKeys: String, CodingKey {
        case source, model, outcome, error, message, confirmed
        case tsStart = "ts_start"
        case tsEnd = "ts_end"
        case durationMs = "duration_ms"
        case toolId = "tool_id"
        case actionId = "action_id"
        case requiresConfirm = "requires_confirm"
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        tsStart = try c.decode(UInt64.self, forKey: .tsStart)
        tsEnd = try c.decode(UInt64.self, forKey: .tsEnd)
        durationMs = try c.decodeIfPresent(UInt64.self, forKey: .durationMs) ?? 0
        if let s = try? c.decode(String.self, forKey: .source) {
            source = s
        } else {
            source = "unknown"
        }
        toolId = try c.decode(String.self, forKey: .toolId)
        actionId = try c.decode(String.self, forKey: .actionId)
        model = try c.decodeIfPresent(String.self, forKey: .model)
        outcome = try c.decodeIfPresent(String.self, forKey: .outcome) ?? "ok"
        error = try c.decodeIfPresent(String.self, forKey: .error)
        message = try c.decodeIfPresent(String.self, forKey: .message)
        requiresConfirm = try c.decodeIfPresent(Bool.self, forKey: .requiresConfirm) ?? false
        confirmed = try c.decodeIfPresent(Bool.self, forKey: .confirmed) ?? false
    }
}

public struct HistoryHit: Decodable, Equatable, Identifiable {
    public let toolId: String
    public let toolName: String?
    public let actionId: String
    public let actionLabel: String?
    public let model: String?
    public let source: String
    public let outcome: String
    public let ok: Bool
    public let tsStart: UInt64
    public let tsEnd: UInt64
    public let durationMs: UInt64
    public let error: String?
    public let message: String?
    public let score: Double
    public let matchKind: String
    public let occurrences: Int

    public var id: String { "\(toolId):\(actionId):\(tsEnd):\(matchKind)" }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        toolId = try c.decode(String.self, forKey: .toolId)
        toolName = try c.decodeIfPresent(String.self, forKey: .toolName)
        actionId = try c.decode(String.self, forKey: .actionId)
        actionLabel = try c.decodeIfPresent(String.self, forKey: .actionLabel)
        model = try c.decodeIfPresent(String.self, forKey: .model)
        source = try c.decodeIfPresent(String.self, forKey: .source) ?? ""
        outcome = try c.decodeIfPresent(String.self, forKey: .outcome) ?? "ok"
        ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? (outcome == "ok")
        tsStart = try c.decodeIfPresent(UInt64.self, forKey: .tsStart) ?? 0
        tsEnd = try c.decodeIfPresent(UInt64.self, forKey: .tsEnd) ?? 0
        durationMs = try c.decodeIfPresent(UInt64.self, forKey: .durationMs) ?? 0
        error = try c.decodeIfPresent(String.self, forKey: .error)
        message = try c.decodeIfPresent(String.self, forKey: .message)
        score = try c.decodeIfPresent(Double.self, forKey: .score) ?? 0
        matchKind = try c.decodeIfPresent(String.self, forKey: .matchKind) ?? "recent"
        occurrences = try c.decodeIfPresent(Int.self, forKey: .occurrences) ?? 1
    }

    enum CodingKeys: String, CodingKey {
        case toolId, toolName, actionId, actionLabel, model, source, outcome, ok
        case tsStart, tsEnd, durationMs, error, message, score, matchKind, occurrences
    }
}

public struct HistorySearchResult: Decodable, Equatable {
    public let items: [HistoryHit]
    public let provider: String
    public let degraded: Bool
    public let totalIndexed: Int

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        items = try c.decodeIfPresent([HistoryHit].self, forKey: .items) ?? []
        provider = try c.decodeIfPresent(String.self, forKey: .provider) ?? "none"
        degraded = try c.decodeIfPresent(Bool.self, forKey: .degraded) ?? false
        totalIndexed = try c.decodeIfPresent(Int.self, forKey: .totalIndexed) ?? 0
    }

    enum CodingKeys: String, CodingKey {
        case items, provider, degraded, totalIndexed
    }
}

// MARK: - Creator

public enum DraftPhase: String, Codable, Equatable {
    case idle, running, validating, ready, failed, installed, discarded
}

public enum CreatorEvent: Decodable, Equatable {
    case status(message: String)
    case log(stream: String, line: String)
    case toolCall(name: String, detail: String)
    case fileWritten(path: String)
    case validation(ok: Bool, errors: [String], warnings: [String])
    case done(summary: String)
    case error(message: String)

    enum CodingKeys: String, CodingKey {
        case kind, message, stream, line, name, detail, path, ok, errors, warnings, summary
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let kind = try c.decode(String.self, forKey: .kind)
        switch kind {
        case "status":
            self = .status(message: try c.decodeIfPresent(String.self, forKey: .message) ?? "")
        case "log":
            self = .log(
                stream: try c.decodeIfPresent(String.self, forKey: .stream) ?? "",
                line: try c.decodeIfPresent(String.self, forKey: .line) ?? ""
            )
        case "tool_call":
            self = .toolCall(
                name: try c.decodeIfPresent(String.self, forKey: .name) ?? "",
                detail: try c.decodeIfPresent(String.self, forKey: .detail) ?? ""
            )
        case "file_written":
            self = .fileWritten(path: try c.decodeIfPresent(String.self, forKey: .path) ?? "")
        case "validation":
            self = .validation(
                ok: try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false,
                errors: try c.decodeIfPresent([String].self, forKey: .errors) ?? [],
                warnings: try c.decodeIfPresent([String].self, forKey: .warnings) ?? []
            )
        case "done":
            self = .done(summary: try c.decodeIfPresent(String.self, forKey: .summary) ?? "")
        case "error":
            self = .error(message: try c.decodeIfPresent(String.self, forKey: .message) ?? "")
        default:
            self = .status(message: kind)
        }
    }
}

public struct ProviderCapabilities: Decodable, Equatable {
    public let streaming: Bool
    public let fileTools: Bool
    public let cancelable: Bool
    public let models: Bool

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        streaming = try c.decodeIfPresent(Bool.self, forKey: .streaming) ?? false
        fileTools = try c.decodeIfPresent(Bool.self, forKey: .fileTools) ?? false
        cancelable = try c.decodeIfPresent(Bool.self, forKey: .cancelable) ?? false
        models = try c.decodeIfPresent(Bool.self, forKey: .models) ?? false
    }

    enum CodingKeys: String, CodingKey {
        case streaming, fileTools, cancelable, models
    }
}

public struct ProviderHint: Decodable, Equatable {
    public let code: String
    public let message: String
    public let action: String?
}

public struct ProviderStatus: Decodable, Equatable {
    public let id: String
    public let displayName: String?
    public let available: Bool
    public let model: String?
    public let modelLabel: String?
    public let detail: String?
    public let hints: [ProviderHint]
    public let capabilities: ProviderCapabilities?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        displayName = try c.decodeIfPresent(String.self, forKey: .displayName)
            ?? c.decodeIfPresent(String.self, forKey: .label)
        available = try c.decodeIfPresent(Bool.self, forKey: .available) ?? false
        model = try c.decodeIfPresent(String.self, forKey: .model)
        modelLabel = try c.decodeIfPresent(String.self, forKey: .modelLabel)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        hints = try c.decodeIfPresent([ProviderHint].self, forKey: .hints) ?? []
        capabilities = try c.decodeIfPresent(ProviderCapabilities.self, forKey: .capabilities)
    }

    public var pillText: String {
        let modelPart = modelLabel ?? model ?? ""
        if available {
            return modelPart.isEmpty ? "Pi 就绪" : "Pi · \(modelPart)"
        }
        let hint = hints.first?.message ?? detail ?? "不可用"
        return "Pi · \(hint)"
    }

    enum CodingKeys: String, CodingKey {
        case id, available, model, detail, hints, capabilities
        case displayName, modelLabel, label
    }
}

public struct ValidateSummary: Decodable, Equatable {
    public let ok: Bool
    public let errors: [String]
    public let warnings: [String]
    public let files: [String]
    public let toolId: String?
    public let toolName: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false
        errors = try c.decodeIfPresent([String].self, forKey: .errors) ?? []
        warnings = try c.decodeIfPresent([String].self, forKey: .warnings) ?? []
        files = try c.decodeIfPresent([String].self, forKey: .files) ?? []
        toolId = try c.decodeIfPresent(String.self, forKey: .toolId)
        toolName = try c.decodeIfPresent(String.self, forKey: .toolName)
    }

    enum CodingKeys: String, CodingKey {
        case ok, errors, warnings, files, toolId, toolName
    }
}

public struct PreviewAction: Decodable, Equatable {
    public let id: String
    public let label: String
    public let confirm: Bool

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? id
        confirm = try c.decodeIfPresent(Bool.self, forKey: .confirm) ?? false
    }

    enum CodingKeys: String, CodingKey {
        case id, label, confirm
    }
}

public struct DraftFile: Decodable, Equatable {
    public let path: String
    public let name: String
    public let content: String

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decodeIfPresent(String.self, forKey: .path) ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? ""
        content = try c.decodeIfPresent(String.self, forKey: .content) ?? ""
    }

    enum CodingKeys: String, CodingKey {
        case path, name, content
    }
}

public struct DraftPreview: Decodable, Equatable {
    public let id: String
    public let name: String
    public let group: String?
    public let icon: String?
    public let toolType: String?
    public let runtime: String?
    public let actions: [PreviewAction]
    public let permissions: [String]
    public let dangerousPermissions: Bool
    public let files: [DraftFile]

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        group = try c.decodeIfPresent(String.self, forKey: .group)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        toolType = try c.decodeIfPresent(String.self, forKey: .toolType)
        runtime = try c.decodeIfPresent(String.self, forKey: .runtime)
        actions = try c.decodeIfPresent([PreviewAction].self, forKey: .actions) ?? []
        permissions = try c.decodeIfPresent([String].self, forKey: .permissions) ?? []
        dangerousPermissions = try c.decodeIfPresent(Bool.self, forKey: .dangerousPermissions) ?? false
        files = try c.decodeIfPresent([DraftFile].self, forKey: .files) ?? []
    }

    enum CodingKeys: String, CodingKey {
        case id, name, group, icon, runtime, actions, permissions, files
        case toolType, dangerousPermissions
    }
}

public struct TestSummary: Decodable, Equatable {
    public let ok: Bool
    public let message: String
    public let output: String?
    public let error: String?
    public let durationMs: UInt64?

    enum CodingKeys: String, CodingKey {
        case ok, message, output, error, durationMs
    }
}

public struct CreatorInstallResult: Decodable, Equatable {
    public let ok: Bool
    public let id: String
    public let path: String
    public let backup: String?
    public let message: String?
}

public struct RelatedToolContext: Decodable, Equatable, Identifiable {
    public let toolId: String
    public let name: String
    public let description: String?
    public let actions: [String]
    public let score: Double

    public var id: String { toolId }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        toolId = try c.decode(String.self, forKey: .toolId)
        name = try c.decode(String.self, forKey: .name)
        description = try c.decodeIfPresent(String.self, forKey: .description)
        actions = try c.decodeIfPresent([String].self, forKey: .actions) ?? []
        score = try c.decodeIfPresent(Double.self, forKey: .score) ?? 0
    }

    enum CodingKeys: String, CodingKey {
        case toolId, name, description, actions, score
    }
}

public struct CreatorDraftView: Decodable, Equatable {
    public let id: String
    public let provider: String
    public let prompt: String
    public let phase: DraftPhase
    public let events: [CreatorEvent]
    public let files: [String]
    public let validate: ValidateSummary?
    public let preview: DraftPreview?
    public let test: TestSummary?
    public let install: CreatorInstallResult?
    public let draftDir: String
    public let createdAt: UInt64?
    public let updatedAt: UInt64?
    public let runtimePref: String?
    public let toolIdHint: String?
    public let nameHint: String?
    public let relatedTools: [RelatedToolContext]
    public let error: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        provider = try c.decodeIfPresent(String.self, forKey: .provider) ?? ""
        prompt = try c.decodeIfPresent(String.self, forKey: .prompt) ?? ""
        if let p = try? c.decode(DraftPhase.self, forKey: .phase) {
            phase = p
        } else if let s = try? c.decode(String.self, forKey: .phase),
                  let p = DraftPhase(rawValue: s) {
            phase = p
        } else {
            phase = .idle
        }
        events = try c.decodeIfPresent([CreatorEvent].self, forKey: .events) ?? []
        files = try c.decodeIfPresent([String].self, forKey: .files) ?? []
        validate = try c.decodeIfPresent(ValidateSummary.self, forKey: .validate)
        preview = try c.decodeIfPresent(DraftPreview.self, forKey: .preview)
        test = try c.decodeIfPresent(TestSummary.self, forKey: .test)
        install = try c.decodeIfPresent(CreatorInstallResult.self, forKey: .install)
        draftDir = try c.decodeIfPresent(String.self, forKey: .draftDir) ?? ""
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
        updatedAt = try c.decodeIfPresent(UInt64.self, forKey: .updatedAt)
        runtimePref = try c.decodeIfPresent(String.self, forKey: .runtimePref)
        toolIdHint = try c.decodeIfPresent(String.self, forKey: .toolIdHint)
        nameHint = try c.decodeIfPresent(String.self, forKey: .nameHint)
        relatedTools = try c.decodeIfPresent([RelatedToolContext].self, forKey: .relatedTools) ?? []
        error = try c.decodeIfPresent(String.self, forKey: .error)
    }

    enum CodingKeys: String, CodingKey {
        case id, provider, prompt, phase, events, files, validate, preview, test, install, error
        case draftDir, createdAt, updatedAt, runtimePref, toolIdHint, nameHint, relatedTools
    }
}

public struct CreatorBootstrap: Decodable, Equatable {
    public let providers: [ProviderStatus]
    public let defaultProvider: String
    public let draft: CreatorDraftView?
    public let skillPath: String?
    public let examplePrompts: [String]
    public let defaultTimeoutSecs: UInt64
    public let creatorShortcutDefault: String

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        providers = try c.decodeIfPresent([ProviderStatus].self, forKey: .providers) ?? []
        defaultProvider = try c.decodeIfPresent(String.self, forKey: .defaultProvider) ?? "pi"
        draft = try c.decodeIfPresent(CreatorDraftView.self, forKey: .draft)
        skillPath = try c.decodeIfPresent(String.self, forKey: .skillPath)
        examplePrompts = try c.decodeIfPresent([String].self, forKey: .examplePrompts) ?? []
        defaultTimeoutSecs = try c.decodeIfPresent(UInt64.self, forKey: .defaultTimeoutSecs) ?? 180
        creatorShortcutDefault = try c.decodeIfPresent(String.self, forKey: .creatorShortcutDefault) ?? ""
    }

    enum CodingKeys: String, CodingKey {
        case providers, defaultProvider, draft, skillPath
        case examplePrompts, defaultTimeoutSecs, creatorShortcutDefault
    }
}

// MARK: - Runtime helpers

public struct RuntimeInfo: Decodable, Equatable {
    public let pid: Int?
    public let socket: String?
    public let startedAt: UInt64?
    public let version: String?

    enum CodingKeys: String, CodingKey {
        case pid, socket, version
        case startedAt = "started_at"
    }
}

public enum QuickbarPaths {
    public static func dataDir(
        env: [String: String] = ProcessInfo.processInfo.environment,
        home: URL = FileManager.default.homeDirectoryForCurrentUser
    ) -> URL {
        if let raw = env["QUICKBAR_DATA"], !raw.isEmpty {
            return URL(fileURLWithPath: raw, isDirectory: true)
        }
        let support = home.appendingPathComponent("Library/Application Support", isDirectory: true)
        // Always the current name. The legacy `com.quickbar.app` folder is
        // migrated by the daemon at startup; resolving it here too made the app
        // and daemon pick different sockets during that first launch (startup
        // timeout alert).
        return support.appendingPathComponent("com.quickbar.desktop", isDirectory: true)
    }

    public static func socketPath(env: [String: String] = ProcessInfo.processInfo.environment) -> String {
        dataDir(env: env).appendingPathComponent("quickbar.sock").path
    }

    public static func runtimePath(env: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        dataDir(env: env).appendingPathComponent("runtime.json")
    }

    public static func windowStatePath(env: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        dataDir(env: env).appendingPathComponent("window_state.json")
    }
}

// MARK: - Settings / wizard DTOs

public struct SuggestionModelOption: Decodable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let kind: String
    public let available: Bool
    public let detail: String?
    public let locality: String?
    public let group: String?
}

/// Chat / AI draft / automation default model option from daemon discovery.
public struct LlmModelOption: Decodable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let kind: String
    public let available: Bool
    public let detail: String?
}

public struct DefaultLlmModelView: Decodable, Equatable {
    public let configured: String
    public let effective: String?
    /// `prefs` | `discovered` | `override` | `none` — where the effective model came from.
    public let source: String?
    public let models: [LlmModelOption]
}

/// Agent Provider metadata from daemon `get_agents`.
public struct AgentProviderView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let installed: Bool
    public let available: Bool
    public let enabled: Bool
    public let commandPath: String?
    public let version: String?
    public let detail: String?
    public let placeholder: Bool
    public let detectStatus: String?
    public let docsUrl: String?
    public let icon: String?
    public let badges: [String]
    public let configFields: [AgentConfigFieldView]

    public init(
        id: String,
        name: String,
        installed: Bool = false,
        available: Bool = false,
        enabled: Bool = false,
        commandPath: String? = nil,
        version: String? = nil,
        detail: String? = nil,
        placeholder: Bool = false,
        detectStatus: String? = nil,
        docsUrl: String? = nil,
        icon: String? = nil,
        badges: [String] = [],
        configFields: [AgentConfigFieldView] = []
    ) {
        self.id = id
        self.name = name
        self.installed = installed
        self.available = available
        self.enabled = enabled
        self.commandPath = commandPath
        self.version = version
        self.detail = detail
        self.placeholder = placeholder
        self.detectStatus = detectStatus
        self.docsUrl = docsUrl
        self.icon = icon
        self.badges = badges
        self.configFields = configFields
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        installed = try c.decodeIfPresent(Bool.self, forKey: .installed) ?? false
        available = try c.decodeIfPresent(Bool.self, forKey: .available) ?? false
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? true
        commandPath = try c.decodeIfPresent(String.self, forKey: .commandPath)
        version = try c.decodeIfPresent(String.self, forKey: .version)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        placeholder = try c.decodeIfPresent(Bool.self, forKey: .placeholder) ?? false
        detectStatus = try c.decodeIfPresent(String.self, forKey: .detectStatus)
        docsUrl = try c.decodeIfPresent(String.self, forKey: .docsUrl)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        badges = try c.decodeIfPresent([String].self, forKey: .badges) ?? []
        configFields = try c.decodeIfPresent([AgentConfigFieldView].self, forKey: .configFields) ?? []
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, installed, available, enabled, commandPath, version, detail, placeholder
        case detectStatus, docsUrl, icon, badges, configFields
    }
}

public struct AgentConfigFieldView: Decodable, Equatable, Identifiable {
    public let kind: String
    public let key: String
    public let label: String
    public let placeholder: String?
    public let required: Bool

    public var id: String { key }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        key = try c.decodeIfPresent(String.self, forKey: .key) ?? kind
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? key
        placeholder = try c.decodeIfPresent(String.self, forKey: .placeholder)
        required = try c.decodeIfPresent(Bool.self, forKey: .required) ?? false
    }

    private enum CodingKeys: String, CodingKey {
        case kind, key, label, placeholder, required
    }
}

public struct AgentProviderConfigView: Decodable, Equatable {
    public let enabled: Bool?
    public let command: String?
    public let extraArgs: [String]
    public let env: [String: String]
    public let defaultModel: String?
    public let defaultEffort: String?
    public let timeoutSecs: Int?
    public let permissions: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled)
        command = try c.decodeIfPresent(String.self, forKey: .command)
        extraArgs = try c.decodeIfPresent([String].self, forKey: .extraArgs) ?? []
        env = try c.decodeIfPresent([String: String].self, forKey: .env) ?? [:]
        defaultModel = try c.decodeIfPresent(String.self, forKey: .defaultModel)
        defaultEffort = try c.decodeIfPresent(String.self, forKey: .defaultEffort)
        timeoutSecs = try c.decodeIfPresent(Int.self, forKey: .timeoutSecs)
        permissions = try c.decodeIfPresent(String.self, forKey: .permissions)
    }

    private enum CodingKeys: String, CodingKey {
        case enabled, command, extraArgs, env, defaultModel, defaultEffort, timeoutSecs, permissions
    }
}

public struct AgentModulesView: Decodable, Equatable {
    public let defaultAgent: String
    public let defaultModel: String
    public let defaultEffort: String
    public let suggest: String
    public let chat: String
    public let automation: String
    public let creator: String
    public let suggestEffort: String
    public let chatEffort: String
    public let automationEffort: String
    public let creatorEffort: String
    public let providersByModule: [String: [String]]

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        defaultAgent = try c.decodeIfPresent(String.self, forKey: .defaultAgent) ?? "pi"
        defaultModel = try c.decodeIfPresent(String.self, forKey: .defaultModel) ?? ""
        defaultEffort = try c.decodeIfPresent(String.self, forKey: .defaultEffort) ?? "default"
        suggest = try c.decodeIfPresent(String.self, forKey: .suggest) ?? "follow"
        chat = try c.decodeIfPresent(String.self, forKey: .chat) ?? "follow"
        automation = try c.decodeIfPresent(String.self, forKey: .automation) ?? "follow"
        creator = try c.decodeIfPresent(String.self, forKey: .creator) ?? "follow"
        suggestEffort = try c.decodeIfPresent(String.self, forKey: .suggestEffort) ?? "default"
        chatEffort = try c.decodeIfPresent(String.self, forKey: .chatEffort) ?? "default"
        automationEffort = try c.decodeIfPresent(String.self, forKey: .automationEffort) ?? "default"
        creatorEffort = try c.decodeIfPresent(String.self, forKey: .creatorEffort) ?? "default"
        providersByModule = try c.decodeIfPresent([String: [String]].self, forKey: .providersByModule) ?? [:]
    }

    private enum CodingKeys: String, CodingKey {
        case defaultAgent, defaultModel, defaultEffort, suggest, chat, automation, creator
        case suggestEffort, chatEffort, automationEffort, creatorEffort, providersByModule
    }
}

public struct AgentsStatusView: Decodable, Equatable {
    public let agents: [AgentProviderView]
    public let defaultAgent: String
    public let defaultEffort: String
    public let detectedCount: Int
    public let extensionPoint: String?
    public let modules: AgentModulesView?
    public let providersConfig: [String: AgentProviderConfigView]
    public let catalog: [AgentCatalogEntryView]
    public let modelsError: String?
    public let modelsRefreshing: Bool

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        agents = try c.decodeIfPresent([AgentProviderView].self, forKey: .agents) ?? []
        defaultAgent = try c.decodeIfPresent(String.self, forKey: .defaultAgent) ?? "pi"
        defaultEffort = try c.decodeIfPresent(String.self, forKey: .defaultEffort) ?? "default"
        detectedCount = try c.decodeIfPresent(Int.self, forKey: .detectedCount) ?? 0
        extensionPoint = try c.decodeIfPresent(String.self, forKey: .extensionPoint)
        modules = try c.decodeIfPresent(AgentModulesView.self, forKey: .modules)
        providersConfig = try c.decodeIfPresent([String: AgentProviderConfigView].self, forKey: .providersConfig) ?? [:]
        catalog = try c.decodeIfPresent([AgentCatalogEntryView].self, forKey: .catalog) ?? []
        modelsError = try c.decodeIfPresent(String.self, forKey: .modelsError)
        modelsRefreshing = try c.decodeIfPresent(Bool.self, forKey: .modelsRefreshing) ?? false
    }

    private enum CodingKeys: String, CodingKey {
        case agents, defaultAgent, defaultEffort, detectedCount, extensionPoint, modules, providersConfig, catalog
        case modelsError, modelsRefreshing
    }
}

public struct AgentCatalogEntryView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let icon: String?
    public let executable: String?
    public let docsUrl: String?
    public let placeholder: Bool
    public let installHint: String?

    public init(
        id: String,
        name: String,
        icon: String? = nil,
        executable: String? = nil,
        docsUrl: String? = nil,
        placeholder: Bool = true,
        installHint: String? = nil
    ) {
        self.id = id
        self.name = name
        self.icon = icon
        self.executable = executable
        self.docsUrl = docsUrl
        self.placeholder = placeholder
        self.installHint = installHint
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        executable = try c.decodeIfPresent(String.self, forKey: .executable)
        docsUrl = try c.decodeIfPresent(String.self, forKey: .docsUrl)
        placeholder = try c.decodeIfPresent(Bool.self, forKey: .placeholder) ?? true
        installHint = try c.decodeIfPresent(String.self, forKey: .installHint)
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, icon, executable, docsUrl, placeholder, installHint
    }
}

// MARK: - Model Engines

public struct EngineProviderView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let installed: Bool
    public let available: Bool
    public let enabled: Bool
    public let autoStart: Bool
    public let runState: String
    public let detectStatus: String
    public let commandPath: String?
    public let version: String?
    public let port: Int
    public let baseUrl: String?
    public let currentModel: String?
    public let modelCount: Int?
    public let detail: String?
    public let placeholder: Bool
    public let logsPath: String?
    public let icon: String?
    public let docsUrl: String?
    public let badges: [String]
    public let diagnostics: String?

    public init(
        id: String,
        name: String,
        installed: Bool = false,
        available: Bool = false,
        enabled: Bool = true,
        autoStart: Bool = false,
        runState: String = "unknown",
        detectStatus: String = "unknown",
        commandPath: String? = nil,
        version: String? = nil,
        port: Int = 0,
        baseUrl: String? = nil,
        currentModel: String? = nil,
        modelCount: Int? = nil,
        detail: String? = nil,
        placeholder: Bool = false,
        logsPath: String? = nil,
        icon: String? = nil,
        docsUrl: String? = nil,
        badges: [String] = [],
        diagnostics: String? = nil
    ) {
        self.id = id
        self.name = name
        self.installed = installed
        self.available = available
        self.enabled = enabled
        self.autoStart = autoStart
        self.runState = runState
        self.detectStatus = detectStatus
        self.commandPath = commandPath
        self.version = version
        self.port = port
        self.baseUrl = baseUrl
        self.currentModel = currentModel
        self.modelCount = modelCount
        self.detail = detail
        self.placeholder = placeholder
        self.logsPath = logsPath
        self.icon = icon
        self.docsUrl = docsUrl
        self.badges = badges
        self.diagnostics = diagnostics
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        installed = try c.decodeIfPresent(Bool.self, forKey: .installed) ?? false
        available = try c.decodeIfPresent(Bool.self, forKey: .available) ?? false
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? true
        autoStart = try c.decodeIfPresent(Bool.self, forKey: .autoStart) ?? false
        runState = try c.decodeIfPresent(String.self, forKey: .runState) ?? "unknown"
        detectStatus = try c.decodeIfPresent(String.self, forKey: .detectStatus) ?? "unknown"
        commandPath = try c.decodeIfPresent(String.self, forKey: .commandPath)
        version = try c.decodeIfPresent(String.self, forKey: .version)
        port = try c.decodeIfPresent(Int.self, forKey: .port) ?? 0
        baseUrl = try c.decodeIfPresent(String.self, forKey: .baseUrl)
        currentModel = try c.decodeIfPresent(String.self, forKey: .currentModel)
        modelCount = try c.decodeIfPresent(Int.self, forKey: .modelCount)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        placeholder = try c.decodeIfPresent(Bool.self, forKey: .placeholder) ?? false
        logsPath = try c.decodeIfPresent(String.self, forKey: .logsPath)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        docsUrl = try c.decodeIfPresent(String.self, forKey: .docsUrl)
        badges = try c.decodeIfPresent([String].self, forKey: .badges) ?? []
        diagnostics = try c.decodeIfPresent(String.self, forKey: .diagnostics)
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, installed, available, enabled, autoStart, runState, detectStatus
        case commandPath, version, port, baseUrl, currentModel, modelCount, detail
        case placeholder, logsPath, icon, docsUrl, badges, diagnostics
    }
}

public struct EngineModelView: Decodable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let engineId: String
    public let kind: String
    public let available: Bool
    /// Local files present. Defaults to `available` when omitted (older daemons).
    public let installed: Bool
    /// Engine can pull this model (Ollama). Defaults to `false` when omitted.
    public let downloadable: Bool
    public let active: Bool
    public let detail: String?
    public let sizeHint: String?

    public init(
        id: String,
        label: String? = nil,
        engineId: String = "",
        kind: String = "chat",
        available: Bool = true,
        installed: Bool? = nil,
        downloadable: Bool = false,
        active: Bool = false,
        detail: String? = nil,
        sizeHint: String? = nil
    ) {
        self.id = id
        self.label = label ?? id
        self.engineId = engineId
        self.kind = kind
        self.available = available
        self.installed = installed ?? available
        self.downloadable = downloadable
        self.active = active
        self.detail = detail
        self.sizeHint = sizeHint
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? id
        engineId = try c.decodeIfPresent(String.self, forKey: .engineId) ?? ""
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "chat"
        available = try c.decodeIfPresent(Bool.self, forKey: .available) ?? true
        installed = try c.decodeIfPresent(Bool.self, forKey: .installed) ?? available
        downloadable = try c.decodeIfPresent(Bool.self, forKey: .downloadable) ?? false
        active = try c.decodeIfPresent(Bool.self, forKey: .active) ?? false
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        sizeHint = try c.decodeIfPresent(String.self, forKey: .sizeHint)
    }

    private enum CodingKeys: String, CodingKey {
        case id, label, engineId, kind, available, installed, downloadable, active, detail, sizeHint
    }
}

public struct EngineCatalogEntryView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let icon: String?
    public let executable: String?
    public let defaultPort: Int?
    public let docsUrl: String?
    public let placeholder: Bool
    public let installHint: String?

    public init(
        id: String,
        name: String,
        icon: String? = nil,
        executable: String? = nil,
        defaultPort: Int? = nil,
        docsUrl: String? = nil,
        placeholder: Bool = true,
        installHint: String? = nil
    ) {
        self.id = id
        self.name = name
        self.icon = icon
        self.executable = executable
        self.defaultPort = defaultPort
        self.docsUrl = docsUrl
        self.placeholder = placeholder
        self.installHint = installHint
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decode(String.self, forKey: .name)
        icon = try c.decodeIfPresent(String.self, forKey: .icon)
        executable = try c.decodeIfPresent(String.self, forKey: .executable)
        defaultPort = try c.decodeIfPresent(Int.self, forKey: .defaultPort)
        docsUrl = try c.decodeIfPresent(String.self, forKey: .docsUrl)
        placeholder = try c.decodeIfPresent(Bool.self, forKey: .placeholder) ?? true
        installHint = try c.decodeIfPresent(String.self, forKey: .installHint)
    }

    private enum CodingKeys: String, CodingKey {
        case id, name, icon, executable, defaultPort, docsUrl, placeholder, installHint
    }
}

public struct EngineProviderConfigView: Decodable, Equatable {
    public let enabled: Bool?
    public let autoStart: Bool?
    public let command: String?
    public let port: Int?
    public let baseUrl: String?
    public let modelsRoot: String?
    public let draftRoot: String?
    public let extraArgs: [String]
    public let env: [String: String]
    public let preferredModel: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled)
        autoStart = try c.decodeIfPresent(Bool.self, forKey: .autoStart)
        command = try c.decodeIfPresent(String.self, forKey: .command)
        port = try c.decodeIfPresent(Int.self, forKey: .port)
        baseUrl = try c.decodeIfPresent(String.self, forKey: .baseUrl)
        modelsRoot = try c.decodeIfPresent(String.self, forKey: .modelsRoot)
        draftRoot = try c.decodeIfPresent(String.self, forKey: .draftRoot)
        extraArgs = try c.decodeIfPresent([String].self, forKey: .extraArgs) ?? []
        env = try c.decodeIfPresent([String: String].self, forKey: .env) ?? [:]
        preferredModel = try c.decodeIfPresent(String.self, forKey: .preferredModel)
    }

    private enum CodingKeys: String, CodingKey {
        case enabled, autoStart, command, port, baseUrl, modelsRoot, draftRoot
        case extraArgs, env, preferredModel
    }
}

public struct EnginesStatusView: Decodable, Equatable {
    public let engines: [EngineProviderView]
    public let detectedCount: Int
    public let catalog: [EngineCatalogEntryView]
    public let providersConfig: [String: EngineProviderConfigView]
    public let models: [String: [EngineModelView]]
    public let embeddingModel: String
    public let semanticRerank: Bool
    public let refreshing: Bool
    /// True when daemon cache is missing or older than the soft freshness window.
    public let stale: Bool
    /// Unix epoch ms of the durable engine-cache snapshot (nil if never probed).
    public let updatedAt: UInt64?
    public let error: String?
    public let extensionPoint: String?

    public init(
        engines: [EngineProviderView] = [],
        detectedCount: Int = 0,
        catalog: [EngineCatalogEntryView] = [],
        providersConfig: [String: EngineProviderConfigView] = [:],
        models: [String: [EngineModelView]] = [:],
        embeddingModel: String = "",
        semanticRerank: Bool = true,
        refreshing: Bool = false,
        stale: Bool = false,
        updatedAt: UInt64? = nil,
        error: String? = nil,
        extensionPoint: String? = nil
    ) {
        self.engines = engines
        self.detectedCount = detectedCount
        self.catalog = catalog
        self.providersConfig = providersConfig
        self.models = models
        self.embeddingModel = embeddingModel
        self.semanticRerank = semanticRerank
        self.refreshing = refreshing
        self.stale = stale
        self.updatedAt = updatedAt
        self.error = error
        self.extensionPoint = extensionPoint
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        engines = try c.decodeIfPresent([EngineProviderView].self, forKey: .engines) ?? []
        detectedCount = try c.decodeIfPresent(Int.self, forKey: .detectedCount) ?? 0
        catalog = try c.decodeIfPresent([EngineCatalogEntryView].self, forKey: .catalog) ?? []
        providersConfig = try c.decodeIfPresent([String: EngineProviderConfigView].self, forKey: .providersConfig) ?? [:]
        models = try c.decodeIfPresent([String: [EngineModelView]].self, forKey: .models) ?? [:]
        embeddingModel = try c.decodeIfPresent(String.self, forKey: .embeddingModel) ?? ""
        semanticRerank = try c.decodeIfPresent(Bool.self, forKey: .semanticRerank) ?? true
        refreshing = try c.decodeIfPresent(Bool.self, forKey: .refreshing) ?? false
        stale = try c.decodeIfPresent(Bool.self, forKey: .stale) ?? false
        updatedAt = try c.decodeIfPresent(UInt64.self, forKey: .updatedAt)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        extensionPoint = try c.decodeIfPresent(String.self, forKey: .extensionPoint)
    }

    private enum CodingKeys: String, CodingKey {
        case engines, detectedCount, catalog, providersConfig, models
        case embeddingModel, semanticRerank, refreshing, stale, updatedAt, error, extensionPoint
    }
}

public struct EngineActionResultView: Decodable, Equatable {
    public let ok: Bool
    public let action: String
    public let engineId: String
    public let message: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false
        action = try c.decodeIfPresent(String.self, forKey: .action) ?? ""
        engineId = try c.decodeIfPresent(String.self, forKey: .engineId) ?? ""
        message = try c.decodeIfPresent(String.self, forKey: .message)
    }

    private enum CodingKeys: String, CodingKey {
        case ok, action, engineId, message
    }
}

public struct EngineActionResponseView: Decodable, Equatable {
    public let result: EngineActionResultView?
    public let engines: EnginesStatusView?
}

public struct AgentProbeResultView: Decodable, Equatable {
    public let providerId: String
    public let probe: AgentProbeView
}

public struct AgentProbeView: Decodable, Equatable {
    public let status: String
    public let statusLabel: String?
    public let installed: Bool
    public let available: Bool
    public let commandPath: String?
    public let version: String?
    public let detail: String?
    public let diagnostics: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? "unknown"
        statusLabel = try c.decodeIfPresent(String.self, forKey: .statusLabel)
        installed = try c.decodeIfPresent(Bool.self, forKey: .installed) ?? false
        available = try c.decodeIfPresent(Bool.self, forKey: .available) ?? false
        commandPath = try c.decodeIfPresent(String.self, forKey: .commandPath)
        version = try c.decodeIfPresent(String.self, forKey: .version)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
        diagnostics = try c.decodeIfPresent(String.self, forKey: .diagnostics)
    }

    private enum CodingKeys: String, CodingKey {
        case status, statusLabel, installed, available, commandPath, version, detail, diagnostics
    }
}

public struct AgentTestResultView: Decodable, Equatable {
    public let providerId: String
    public let result: AgentTestInnerView
}

public struct AgentTestInnerView: Decodable, Equatable {
    public let ok: Bool
    public let message: String
    public let diagnostics: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false
        message = try c.decodeIfPresent(String.self, forKey: .message) ?? ""
        diagnostics = try c.decodeIfPresent(String.self, forKey: .diagnostics)
    }

    private enum CodingKeys: String, CodingKey {
        case ok, message, diagnostics
    }
}

public struct RecommendedEmbeddingModel: Decodable, Equatable, Identifiable {
    public let id: String
    public let label: String
    public let sizeHint: String
}

public struct SemanticSettingsView: Decodable, Equatable {
    public let enabled: Bool
    public let embeddingModel: String
    public let resolvedModel: String
    public let provider: String
    public let availableModels: [String]
    public let recommendedModels: [RecommendedEmbeddingModel]
    public let keepAlive: String
    public let ollamaRunning: Bool
    public let ollamaBinaryFound: Bool
    public let ollamaAutoStarted: Bool
    public let ollamaDetail: String?
    public let detail: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? true
        embeddingModel = try c.decodeIfPresent(String.self, forKey: .embeddingModel) ?? ""
        resolvedModel = try c.decodeIfPresent(String.self, forKey: .resolvedModel) ?? ""
        provider = try c.decodeIfPresent(String.self, forKey: .provider) ?? "lexical"
        availableModels = try c.decodeIfPresent([String].self, forKey: .availableModels) ?? []
        recommendedModels = try c.decodeIfPresent([RecommendedEmbeddingModel].self, forKey: .recommendedModels) ?? []
        keepAlive = try c.decodeIfPresent(String.self, forKey: .keepAlive) ?? "30m"
        ollamaRunning = try c.decodeIfPresent(Bool.self, forKey: .ollamaRunning) ?? false
        ollamaBinaryFound = try c.decodeIfPresent(Bool.self, forKey: .ollamaBinaryFound) ?? false
        ollamaAutoStarted = try c.decodeIfPresent(Bool.self, forKey: .ollamaAutoStarted) ?? false
        ollamaDetail = try c.decodeIfPresent(String.self, forKey: .ollamaDetail)
        detail = try c.decodeIfPresent(String.self, forKey: .detail)
    }

    enum CodingKeys: String, CodingKey {
        case enabled, embeddingModel, resolvedModel, provider, availableModels
        case recommendedModels, keepAlive, ollamaRunning, ollamaBinaryFound
        case ollamaAutoStarted, ollamaDetail, detail
    }
}

public struct OllamaPullResult: Decodable, Equatable {
    public let ok: Bool
    public let model: String
    public let log: String
    public let error: String?
}

public struct AutostartStatus: Decodable, Equatable {
    public let enabled: Bool
    public let appPath: String
    public let appName: String

    enum CodingKeys: String, CodingKey {
        case enabled
        case appPath = "app_path"
        case appName = "app_name"
    }
}

public struct PiStatus: Decodable, Equatable {
    public let pi: BinaryProbe
    public let configDir: String
    public let configDirSource: String
    public let modelsPath: String
    public let modelsExists: Bool
    public let splashConfigured: Bool
    public let splashModelCount: Int
    public let splashModelIds: [String]
    public let error: String?

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        pi = try c.decodeIfPresent(BinaryProbe.self, forKey: .pi) ?? BinaryProbe(found: false, path: nil, version: nil)
        configDir = try c.decodeIfPresent(String.self, forKey: .configDir) ?? ""
        configDirSource = try c.decodeIfPresent(String.self, forKey: .configDirSource) ?? ""
        modelsPath = try c.decodeIfPresent(String.self, forKey: .modelsPath) ?? ""
        modelsExists = try c.decodeIfPresent(Bool.self, forKey: .modelsExists) ?? false
        splashConfigured = try c.decodeIfPresent(Bool.self, forKey: .splashConfigured) ?? false
        splashModelCount = try c.decodeIfPresent(Int.self, forKey: .splashModelCount) ?? 0
        splashModelIds = try c.decodeIfPresent([String].self, forKey: .splashModelIds) ?? []
        error = try c.decodeIfPresent(String.self, forKey: .error)
    }

    enum CodingKeys: String, CodingKey {
        case pi, configDir, configDirSource, modelsPath, modelsExists
        case splashConfigured, splashModelCount, splashModelIds, error
    }
}

public struct PiConfigureResult: Decodable, Equatable {
    public let ok: Bool
    public let message: String
    public let modelsPath: String
    public let created: Bool
    public let backedUp: Bool
    public let backupPath: String?
    public let modelIds: [String]
    public let changed: Bool
    public let status: PiStatus
}

public struct DepsInstallResult: Decodable, Equatable {
    public let ok: Bool
    public let message: String
    public let outputTail: String
    public let deps: DepsStatus
}

public struct WizardStatus: Decodable, Equatable {
    public let wizardCompleted: Bool
    public let shouldAutoOpen: Bool
    public let deps: DepsStatus
    public let modelsRoot: String?
    public let modelsRootSource: String?
    public let modelsCount: Int
    public let modelNames: [String]
    public let modelsError: String?
    public let draftRoot: String?
    public let pi: PiStatus

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        wizardCompleted = try c.decodeIfPresent(Bool.self, forKey: .wizardCompleted) ?? false
        shouldAutoOpen = try c.decodeIfPresent(Bool.self, forKey: .shouldAutoOpen) ?? false
        deps = try c.decode(DepsStatus.self, forKey: .deps)
        modelsRoot = try c.decodeIfPresent(String.self, forKey: .modelsRoot)
        modelsRootSource = try c.decodeIfPresent(String.self, forKey: .modelsRootSource)
        modelsCount = try c.decodeIfPresent(Int.self, forKey: .modelsCount) ?? 0
        modelNames = try c.decodeIfPresent([String].self, forKey: .modelNames) ?? []
        modelsError = try c.decodeIfPresent(String.self, forKey: .modelsError)
        draftRoot = try c.decodeIfPresent(String.self, forKey: .draftRoot)
        pi = try c.decode(PiStatus.self, forKey: .pi)
    }

    enum CodingKeys: String, CodingKey {
        case wizardCompleted, shouldAutoOpen, deps, modelsRoot, modelsRootSource
        case modelsCount, modelNames, modelsError, draftRoot, pi
    }
}

public struct MetricsReport: Decodable, Equatable {
    public let pid: UInt32
    public let uptimeSecs: UInt64
    public let startedAt: UInt64
    public let socket: String
    public let dataDir: String
    public let toolCount: Int
    public let actionsOk: UInt64
    public let actionsFail: UInt64
    public let actionsDenied: UInt64
    public let lastActionAt: UInt64?
    public let auditPath: String
    public let auditBytes: UInt64
    public let daemonLogPath: String
    public let daemonLogBytes: UInt64
    public let crashLogPath: String

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        pid = try c.decodeIfPresent(UInt32.self, forKey: .pid) ?? 0
        uptimeSecs = try c.decodeIfPresent(UInt64.self, forKey: .uptimeSecs) ?? 0
        startedAt = try c.decodeIfPresent(UInt64.self, forKey: .startedAt) ?? 0
        socket = try c.decodeIfPresent(String.self, forKey: .socket) ?? ""
        dataDir = try c.decodeIfPresent(String.self, forKey: .dataDir) ?? ""
        toolCount = try c.decodeIfPresent(Int.self, forKey: .toolCount) ?? 0
        actionsOk = try c.decodeIfPresent(UInt64.self, forKey: .actionsOk) ?? 0
        actionsFail = try c.decodeIfPresent(UInt64.self, forKey: .actionsFail) ?? 0
        actionsDenied = try c.decodeIfPresent(UInt64.self, forKey: .actionsDenied) ?? 0
        lastActionAt = try c.decodeIfPresent(UInt64.self, forKey: .lastActionAt)
        auditPath = try c.decodeIfPresent(String.self, forKey: .auditPath) ?? ""
        auditBytes = try c.decodeIfPresent(UInt64.self, forKey: .auditBytes) ?? 0
        daemonLogPath = try c.decodeIfPresent(String.self, forKey: .daemonLogPath) ?? ""
        daemonLogBytes = try c.decodeIfPresent(UInt64.self, forKey: .daemonLogBytes) ?? 0
        crashLogPath = try c.decodeIfPresent(String.self, forKey: .crashLogPath) ?? ""
    }

    enum CodingKeys: String, CodingKey {
        case pid, socket
        case uptimeSecs = "uptime_secs"
        case startedAt = "started_at"
        case dataDir = "data_dir"
        case toolCount = "tool_count"
        case actionsOk = "actions_ok"
        case actionsFail = "actions_fail"
        case actionsDenied = "actions_denied"
        case lastActionAt = "last_action_at"
        case auditPath = "audit_path"
        case auditBytes = "audit_bytes"
        case daemonLogPath = "daemon_log_path"
        case daemonLogBytes = "daemon_log_bytes"
        case crashLogPath = "crash_log_path"
    }
}

public struct UsageStats: Decodable, Equatable {
    public let pinned: [String]?
    // Flexible bag; daemon returns usage map under various shapes.
}

public struct UninstallResult: Decodable, Equatable {
    public let ok: Bool
    public let id: String
    public let removed: String?
    public let backup: String?
    public let source: String
    public let message: String?
}

public struct PermissionRow: Decodable, Equatable, Identifiable {
    public let toolId: String
    public let name: String
    public let toolType: String
    public let runtime: String?
    public let permissions: [String]
    public let dangerous: Bool
    public let acked: Bool
    public let confirmActions: [String]

    public var id: String { toolId }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        toolId = try c.decodeIfPresent(String.self, forKey: .toolId)
            ?? c.decodeIfPresent(String.self, forKey: .tool_id)
            ?? ""
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? toolId
        toolType = try c.decodeIfPresent(String.self, forKey: .toolType)
            ?? c.decodeIfPresent(String.self, forKey: .tool_type)
            ?? ""
        runtime = try c.decodeIfPresent(String.self, forKey: .runtime)
        permissions = try c.decodeIfPresent([String].self, forKey: .permissions) ?? []
        dangerous = try c.decodeIfPresent(Bool.self, forKey: .dangerous) ?? false
        acked = try c.decodeIfPresent(Bool.self, forKey: .acked) ?? false
        confirmActions = try c.decodeIfPresent([String].self, forKey: .confirmActions)
            ?? c.decodeIfPresent([String].self, forKey: .confirm_actions)
            ?? []
    }

    enum CodingKeys: String, CodingKey {
        case toolId, name, toolType, runtime, permissions, dangerous, acked, confirmActions
        case tool_id, tool_type, confirm_actions
    }
}


// MARK: - v0.7 Automation / Chat / Intent

public struct IntentRoute: Decodable, Equatable {
    public let kind: String
    public let confidence: Double
    public let reason: String
    public let title: String?
    public let scheduleHint: String?
    public let promptDraft: String?

    enum CodingKeys: String, CodingKey {
        case kind, confidence, reason, title
        case scheduleHint, promptDraft
        case schedule_hint, prompt_draft
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? "unknown"
        confidence = try c.decodeIfPresent(Double.self, forKey: .confidence) ?? 0
        reason = try c.decodeIfPresent(String.self, forKey: .reason) ?? ""
        title = try c.decodeIfPresent(String.self, forKey: .title)
        scheduleHint = try c.decodeIfPresent(String.self, forKey: .scheduleHint)
            ?? c.decodeIfPresent(String.self, forKey: .schedule_hint)
        promptDraft = try c.decodeIfPresent(String.self, forKey: .promptDraft)
            ?? c.decodeIfPresent(String.self, forKey: .prompt_draft)
    }
}

public struct AutomationTriggerView: Decodable, Equatable {
    public let type: String
    public let kind: String?
    public let rrule: String?
    public let everyMinutes: UInt64?
    public let at: UInt64?
    public let timezone: String?
    public let dtstart: UInt64?
    public let nextRunAt: UInt64?

    public init(
        type: String = "manual",
        kind: String? = nil,
        rrule: String? = nil,
        everyMinutes: UInt64? = nil,
        at: UInt64? = nil,
        timezone: String? = nil,
        dtstart: UInt64? = nil,
        nextRunAt: UInt64? = nil
    ) {
        self.type = type
        self.kind = kind
        self.rrule = rrule
        self.everyMinutes = everyMinutes
        self.at = at
        self.timezone = timezone
        self.dtstart = dtstart
        self.nextRunAt = nextRunAt
    }

    enum CodingKeys: String, CodingKey {
        case type, kind, rrule, timezone, dtstart, at
        case everyMinutes, nextRunAt
        case every_minutes, next_run_at
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        type = try c.decodeIfPresent(String.self, forKey: .type) ?? "manual"
        kind = try c.decodeIfPresent(String.self, forKey: .kind)
        rrule = try c.decodeIfPresent(String.self, forKey: .rrule)
        everyMinutes = try c.decodeIfPresent(UInt64.self, forKey: .everyMinutes)
            ?? c.decodeIfPresent(UInt64.self, forKey: .every_minutes)
        at = try c.decodeIfPresent(UInt64.self, forKey: .at)
        timezone = try c.decodeIfPresent(String.self, forKey: .timezone)
        dtstart = try c.decodeIfPresent(UInt64.self, forKey: .dtstart)
        nextRunAt = try c.decodeIfPresent(UInt64.self, forKey: .nextRunAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .next_run_at)
    }
}

public struct AutomationAgentView: Decodable, Equatable {
    public let provider: String
    public let model: String?
    public let allowedCapabilities: [String]
    public let effort: String?

    enum CodingKeys: String, CodingKey {
        case provider, model, allowedCapabilities, allowed_capabilities, effort
    }

    public init(
        provider: String = "pi",
        model: String? = nil,
        allowedCapabilities: [String] = [],
        effort: String? = nil
    ) {
        self.provider = provider
        self.model = model
        self.allowedCapabilities = allowedCapabilities
        self.effort = effort
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        provider = try c.decodeIfPresent(String.self, forKey: .provider) ?? "pi"
        model = try c.decodeIfPresent(String.self, forKey: .model)
        allowedCapabilities = try c.decodeIfPresent([String].self, forKey: .allowedCapabilities)
            ?? c.decodeIfPresent([String].self, forKey: .allowed_capabilities)
            ?? []
        effort = try c.decodeIfPresent(String.self, forKey: .effort)
    }
}

public struct AutomationView: Decodable, Equatable, Identifiable {
    public let id: String
    public let name: String
    public let enabled: Bool
    public let prompt: String
    public let trigger: AutomationTriggerView?
    public let agent: AutomationAgentView?
    public let resultsTo: String?
    public let updatedAt: UInt64?

    enum CodingKeys: String, CodingKey {
        case id, name, enabled, prompt, trigger, agent
        case resultsTo, results_to, updatedAt, updated_at
    }

    public init(
        id: String,
        name: String,
        enabled: Bool = true,
        prompt: String = "",
        trigger: AutomationTriggerView? = nil,
        agent: AutomationAgentView? = nil,
        resultsTo: String? = nil,
        updatedAt: UInt64? = nil
    ) {
        self.id = id
        self.name = name
        self.enabled = enabled
        self.prompt = prompt
        self.trigger = trigger
        self.agent = agent
        self.resultsTo = resultsTo
        self.updatedAt = updatedAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        name = try c.decodeIfPresent(String.self, forKey: .name) ?? id
        enabled = try c.decodeIfPresent(Bool.self, forKey: .enabled) ?? true
        prompt = try c.decodeIfPresent(String.self, forKey: .prompt) ?? ""
        trigger = try c.decodeIfPresent(AutomationTriggerView.self, forKey: .trigger)
        agent = try c.decodeIfPresent(AutomationAgentView.self, forKey: .agent)
        resultsTo = try c.decodeIfPresent(String.self, forKey: .resultsTo)
            ?? c.decodeIfPresent(String.self, forKey: .results_to)
        updatedAt = try c.decodeIfPresent(UInt64.self, forKey: .updatedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .updated_at)
    }
}

public struct AutomationCapabilityCallView: Decodable, Equatable, Identifiable, Sendable {
    public let capabilityId: String
    public let startedAt: UInt64
    public let endedAt: UInt64
    public let durationMs: UInt64
    public let outcome: String
    public let summary: String?
    public let error: String?
    /// Inner invoke result (`capabilityCalls[].result`), including `confirmationToken`.
    public let resultJSON: Data?
    /// Original invoke args when the daemon persisted them.
    public let argsJSON: Data?
    /// Top-level token if a caller stored the full InvokeResult on the call.
    public let confirmationToken: String?

    public var id: String { "\(capabilityId)-\(startedAt)" }

    /// Prefer `result.confirmationToken`, then a top-level token on the call.
    public var resolvedConfirmationToken: String? {
        if let token = Self.token(fromJSON: resultJSON) { return token }
        if let confirmationToken {
            let trimmed = confirmationToken.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { return trimmed }
        }
        return nil
    }

    enum CodingKeys: String, CodingKey {
        case capabilityId, startedAt, endedAt, durationMs, outcome, summary, error
        case result, args, confirmationToken
        case capability_id, started_at, ended_at, duration_ms
        case confirmation_token
    }

    public init(
        capabilityId: String,
        startedAt: UInt64 = 0,
        endedAt: UInt64 = 0,
        durationMs: UInt64 = 0,
        outcome: String = "",
        summary: String? = nil,
        error: String? = nil,
        resultJSON: Data? = nil,
        argsJSON: Data? = nil,
        confirmationToken: String? = nil
    ) {
        self.capabilityId = capabilityId
        self.startedAt = startedAt
        self.endedAt = endedAt
        self.durationMs = durationMs
        self.outcome = outcome
        self.summary = summary
        self.error = error
        self.resultJSON = resultJSON
        self.argsJSON = argsJSON
        self.confirmationToken = confirmationToken
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        capabilityId = try c.decodeIfPresent(String.self, forKey: .capabilityId)
            ?? c.decodeIfPresent(String.self, forKey: .capability_id)
            ?? ""
        startedAt = try c.decodeIfPresent(UInt64.self, forKey: .startedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .started_at)
            ?? 0
        endedAt = try c.decodeIfPresent(UInt64.self, forKey: .endedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .ended_at)
            ?? 0
        durationMs = try c.decodeIfPresent(UInt64.self, forKey: .durationMs)
            ?? c.decodeIfPresent(UInt64.self, forKey: .duration_ms)
            ?? 0
        outcome = try c.decodeIfPresent(String.self, forKey: .outcome) ?? ""
        summary = try c.decodeIfPresent(String.self, forKey: .summary)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        confirmationToken = try c.decodeIfPresent(String.self, forKey: .confirmationToken)
            ?? c.decodeIfPresent(String.self, forKey: .confirmation_token)
        if let result = try c.decodeIfPresent(AnyCodable.self, forKey: .result) {
            resultJSON = ConfirmationTokenLogic.jsonData(from: result.value)
        } else {
            resultJSON = nil
        }
        if let args = try c.decodeIfPresent(AnyCodable.self, forKey: .args) {
            argsJSON = ConfirmationTokenLogic.jsonData(from: args.value)
        } else {
            argsJSON = nil
        }
    }

    private static func token(fromJSON data: Data?) -> String? {
        guard let data,
              let obj = ConfirmationTokenLogic.jsonObject(from: data)
        else { return nil }
        let raw = (obj["confirmationToken"] as? String) ?? (obj["confirmation_token"] as? String)
        guard let raw else { return nil }
        let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? nil : trimmed
    }
}

/// `capability_invoke` payload. Envelope `ok` stays true even when the invoke
/// itself needs confirmation or is denied.
public struct CapabilityInvokeResult: Decodable, Equatable, Sendable {
    public let ok: Bool
    public let capabilityId: String
    public let outcome: String?
    public let error: String?
    public let needsConfirmation: Bool?
    public let confirmationToken: String?

    enum CodingKeys: String, CodingKey {
        case ok, outcome, error, result
        case capabilityId, needsConfirmation, confirmationToken
        case capability_id, needs_confirmation, confirmation_token
    }

    public init(
        ok: Bool,
        capabilityId: String,
        outcome: String? = nil,
        error: String? = nil,
        needsConfirmation: Bool? = nil,
        confirmationToken: String? = nil
    ) {
        self.ok = ok
        self.capabilityId = capabilityId
        self.outcome = outcome
        self.error = error
        self.needsConfirmation = needsConfirmation
        self.confirmationToken = confirmationToken
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        ok = try c.decodeIfPresent(Bool.self, forKey: .ok) ?? false
        capabilityId = try c.decodeIfPresent(String.self, forKey: .capabilityId)
            ?? c.decodeIfPresent(String.self, forKey: .capability_id)
            ?? ""
        outcome = try c.decodeIfPresent(String.self, forKey: .outcome)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        needsConfirmation = try c.decodeIfPresent(Bool.self, forKey: .needsConfirmation)
            ?? c.decodeIfPresent(Bool.self, forKey: .needs_confirmation)
        let top = try c.decodeIfPresent(String.self, forKey: .confirmationToken)
            ?? c.decodeIfPresent(String.self, forKey: .confirmation_token)
        if let top, !top.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            confirmationToken = top
        } else if let result = try c.decodeIfPresent(AnyCodable.self, forKey: .result),
                  let dict = result.value as? [String: Any]
        {
            let nested = (dict["confirmationToken"] as? String)
                ?? (dict["confirmation_token"] as? String)
            confirmationToken = nested
        } else {
            confirmationToken = nil
        }
    }
}

/// One capability call waiting for a one-time confirmation token.
public struct PendingConfirmationView: Decodable, Equatable, Identifiable, Sendable {
    public let capabilityId: String
    public let argsHash: String
    public let tokenId: String
    public let confirmationToken: String
    public let issuedAt: UInt64
    public let expiresAt: UInt64
    public let argsJSON: Data?
    public let outcome: String?

    public var id: String { "\(capabilityId)-\(tokenId)" }

    enum CodingKeys: String, CodingKey {
        case capabilityId, argsHash, tokenId, confirmationToken, issuedAt, expiresAt, outcome
        case argsJson, args, argsJSON
        case capability_id, args_hash, token_id, confirmation_token, issued_at, expires_at, args_json
    }

    public init(
        capabilityId: String,
        argsHash: String = "",
        tokenId: String = "",
        confirmationToken: String = "",
        issuedAt: UInt64 = 0,
        expiresAt: UInt64 = 0,
        argsJSON: Data? = nil,
        outcome: String? = nil
    ) {
        self.capabilityId = capabilityId
        self.argsHash = argsHash
        self.tokenId = tokenId
        self.confirmationToken = confirmationToken
        self.issuedAt = issuedAt
        self.expiresAt = expiresAt
        self.argsJSON = argsJSON
        self.outcome = outcome
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        capabilityId = try c.decodeIfPresent(String.self, forKey: .capabilityId)
            ?? c.decodeIfPresent(String.self, forKey: .capability_id)
            ?? ""
        argsHash = try c.decodeIfPresent(String.self, forKey: .argsHash)
            ?? c.decodeIfPresent(String.self, forKey: .args_hash)
            ?? ""
        tokenId = try c.decodeIfPresent(String.self, forKey: .tokenId)
            ?? c.decodeIfPresent(String.self, forKey: .token_id)
            ?? ""
        confirmationToken = try c.decodeIfPresent(String.self, forKey: .confirmationToken)
            ?? c.decodeIfPresent(String.self, forKey: .confirmation_token)
            ?? ""
        issuedAt = Self.decodeMillis(c, .issuedAt, .issued_at)
        expiresAt = Self.decodeMillis(c, .expiresAt, .expires_at)
        outcome = try c.decodeIfPresent(String.self, forKey: .outcome)
        if let args = try c.decodeIfPresent(AnyCodable.self, forKey: .argsJson)
            ?? c.decodeIfPresent(AnyCodable.self, forKey: .argsJSON)
            ?? c.decodeIfPresent(AnyCodable.self, forKey: .args_json)
            ?? c.decodeIfPresent(AnyCodable.self, forKey: .args)
        {
            argsJSON = ConfirmationTokenLogic.jsonData(from: args.value)
        } else {
            argsJSON = nil
        }
    }

    private static func decodeMillis(
        _ c: KeyedDecodingContainer<CodingKeys>,
        _ camel: CodingKeys,
        _ snake: CodingKeys
    ) -> UInt64 {
        if let value = try? c.decodeIfPresent(UInt64.self, forKey: camel) { return value }
        if let value = try? c.decodeIfPresent(UInt64.self, forKey: snake) { return value }
        if let value = try? c.decodeIfPresent(Int.self, forKey: camel), value > 0 { return UInt64(value) }
        if let value = try? c.decodeIfPresent(Int.self, forKey: snake), value > 0 { return UInt64(value) }
        return 0
    }
}

/// Unexecuted plan tail kept so confirm can resume after a pause.
public struct PlannedCapabilityCallView: Decodable, Equatable, Sendable {
    public let capability: String
    public let argsJSON: Data?

    enum CodingKeys: String, CodingKey {
        case capability, args
    }

    public init(capability: String, argsJSON: Data? = nil) {
        self.capability = capability
        self.argsJSON = argsJSON
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        capability = try c.decodeIfPresent(String.self, forKey: .capability) ?? ""
        if let args = try c.decodeIfPresent(AnyCodable.self, forKey: .args) {
            argsJSON = ConfirmationTokenLogic.jsonData(from: args.value)
        } else {
            argsJSON = nil
        }
    }
}

public struct AutomationRunView: Decodable, Equatable, Identifiable {
    public let runId: String
    public let automationId: String
    public let status: String
    public let prompt: String?
    public let outputSummary: String?
    public let error: String?
    public let triggeredAt: UInt64?
    public let startedAt: UInt64?
    public let endedAt: UInt64?
    public let manual: Bool?
    public let capabilityCalls: [AutomationCapabilityCallView]
    public let pendingConfirmations: [PendingConfirmationView]
    public let remainingCalls: [PlannedCapabilityCallView]

    public var id: String { runId }

    enum CodingKeys: String, CodingKey {
        case runId, automationId, status, prompt, error, manual
        case outputSummary, triggeredAt, startedAt, endedAt, capabilityCalls
        case pendingConfirmations, remainingCalls
        case run_id, automation_id, output_summary, triggered_at
        case started_at, ended_at, capability_calls
        case pending_confirmations, remaining_calls
    }

    public init(
        runId: String,
        automationId: String,
        status: String,
        prompt: String? = nil,
        outputSummary: String? = nil,
        error: String? = nil,
        triggeredAt: UInt64? = nil,
        startedAt: UInt64? = nil,
        endedAt: UInt64? = nil,
        manual: Bool? = nil,
        capabilityCalls: [AutomationCapabilityCallView] = [],
        pendingConfirmations: [PendingConfirmationView] = [],
        remainingCalls: [PlannedCapabilityCallView] = []
    ) {
        self.runId = runId
        self.automationId = automationId
        self.status = status
        self.prompt = prompt
        self.outputSummary = outputSummary
        self.error = error
        self.triggeredAt = triggeredAt
        self.startedAt = startedAt
        self.endedAt = endedAt
        self.manual = manual
        self.capabilityCalls = capabilityCalls
        self.pendingConfirmations = pendingConfirmations
        self.remainingCalls = remainingCalls
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        runId = try c.decodeIfPresent(String.self, forKey: .runId)
            ?? c.decodeIfPresent(String.self, forKey: .run_id)
            ?? ""
        automationId = try c.decodeIfPresent(String.self, forKey: .automationId)
            ?? c.decodeIfPresent(String.self, forKey: .automation_id)
            ?? ""
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? "unknown"
        prompt = try c.decodeIfPresent(String.self, forKey: .prompt)
        outputSummary = try c.decodeIfPresent(String.self, forKey: .outputSummary)
            ?? c.decodeIfPresent(String.self, forKey: .output_summary)
        error = try c.decodeIfPresent(String.self, forKey: .error)
        triggeredAt = try c.decodeIfPresent(UInt64.self, forKey: .triggeredAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .triggered_at)
        startedAt = try c.decodeIfPresent(UInt64.self, forKey: .startedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .started_at)
        endedAt = try c.decodeIfPresent(UInt64.self, forKey: .endedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .ended_at)
        manual = try c.decodeIfPresent(Bool.self, forKey: .manual)
        capabilityCalls = try c.decodeIfPresent([AutomationCapabilityCallView].self, forKey: .capabilityCalls)
            ?? c.decodeIfPresent([AutomationCapabilityCallView].self, forKey: .capability_calls)
            ?? []
        pendingConfirmations = try c.decodeIfPresent([PendingConfirmationView].self, forKey: .pendingConfirmations)
            ?? c.decodeIfPresent([PendingConfirmationView].self, forKey: .pending_confirmations)
            ?? []
        remainingCalls = try c.decodeIfPresent([PlannedCapabilityCallView].self, forKey: .remainingCalls)
            ?? c.decodeIfPresent([PlannedCapabilityCallView].self, forKey: .remaining_calls)
            ?? []
    }
}

public struct ChatMessageView: Decodable, Equatable, Identifiable {
    public let role: String
    public let content: String
    public let createdAt: UInt64
    public let messageId: String?

    public var id: String { messageId ?? "\(createdAt)-\(role)-\(content.hashValue)" }

    enum CodingKeys: String, CodingKey {
        case role, content, id
        case createdAt, created_at
    }

    public init(role: String, content: String, createdAt: UInt64, id: String? = nil) {
        self.role = role
        self.content = content
        self.createdAt = createdAt
        self.messageId = id
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        role = try c.decodeIfPresent(String.self, forKey: .role) ?? "user"
        content = try c.decodeIfPresent(String.self, forKey: .content) ?? ""
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .created_at)
            ?? 0
        messageId = try c.decodeIfPresent(String.self, forKey: .id)
    }
}

/// One ordered chat event from `chat_show.items[]` (v0.12).
public struct ChatEventItemView: Decodable, Equatable, Identifiable {
    public let ordinal: Int
    /// `false` when the payload omitted `ordinal` (legacy / degraded rows).
    public let ordinalPresent: Bool
    public let kind: String
    public let role: String?
    public let content: String?
    /// JSON object payload; missing / non-object values decode as `nil`.
    public let payloadData: Data?
    public let createdAt: UInt64

    public var id: String { "\(ordinal)-\(kind)-\(createdAt)" }

    public var payload: [String: Any]? {
        guard let payloadData else { return nil }
        return (try? JSONSerialization.jsonObject(with: payloadData)) as? [String: Any]
    }

    enum CodingKeys: String, CodingKey {
        case ordinal, kind, role, content, payload
        case createdAt, created_at
    }

    public init(
        ordinal: Int,
        kind: String,
        role: String? = nil,
        content: String? = nil,
        payload: [String: Any]? = nil,
        createdAt: UInt64,
        ordinalPresent: Bool = true
    ) {
        self.ordinal = ordinal
        self.ordinalPresent = ordinalPresent
        self.kind = kind
        self.role = role
        self.content = content
        self.payloadData = ChatEventItemView.encodePayload(payload)
        self.createdAt = createdAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        if let n = try c.decodeIfPresent(Int.self, forKey: .ordinal) {
            ordinal = n
            ordinalPresent = true
        } else if let n = try c.decodeIfPresent(UInt64.self, forKey: .ordinal) {
            ordinal = Int(n)
            ordinalPresent = true
        } else {
            ordinal = 0
            ordinalPresent = false
        }
        kind = (try c.decodeIfPresent(String.self, forKey: .kind) ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        role = try c.decodeIfPresent(String.self, forKey: .role)
        content = try c.decodeIfPresent(String.self, forKey: .content)
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .created_at)
            ?? 0
        payloadData = Self.decodePayload(from: c)
    }

    public static func == (lhs: ChatEventItemView, rhs: ChatEventItemView) -> Bool {
        lhs.ordinal == rhs.ordinal
            && lhs.ordinalPresent == rhs.ordinalPresent
            && lhs.kind == rhs.kind
            && lhs.role == rhs.role
            && lhs.content == rhs.content
            && lhs.payloadData == rhs.payloadData
            && lhs.createdAt == rhs.createdAt
    }

    public func payloadString(_ key: String) -> String? {
        ChatEventLog.stringValue(payload?[key])
    }

    public func payloadBool(_ key: String) -> Bool? {
        ChatEventLog.boolValue(payload?[key])
    }

    public func payloadInt(_ key: String) -> Int? {
        ChatEventLog.intValue(payload?[key])
    }

    private static func decodePayload(from c: KeyedDecodingContainer<CodingKeys>) -> Data? {
        guard c.contains(.payload) else { return nil }
        if (try? c.decodeNil(forKey: .payload)) == true { return nil }
        guard let any = try? c.decode(AnyCodable.self, forKey: .payload) else { return nil }
        guard let dict = any.value as? [String: Any] else { return nil }
        return encodePayload(dict)
    }

    static func encodePayload(_ payload: [String: Any]?) -> Data? {
        guard let payload, JSONSerialization.isValidJSONObject(payload) else { return nil }
        return try? JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
    }
}

/// Skips malformed items so one bad object cannot fail the whole session.
private struct LossyChatEventItem: Decodable {
    let value: ChatEventItemView?
    init(from decoder: Decoder) throws {
        value = try? ChatEventItemView(from: decoder)
    }
}

public struct ChatSessionView: Decodable, Equatable, Identifiable {
    public let id: String
    public let title: String
    public let createdAt: UInt64
    public let updatedAt: UInt64
    public let model: String?
    public let effort: String?
    public let messages: [ChatMessageView]
    public let items: [ChatEventItemView]
    /// `true` when the response included an `items` key (even if empty).
    public let itemsFieldPresent: Bool

    enum CodingKeys: String, CodingKey {
        case id, title, model, effort, messages, items
        case createdAt, updatedAt, created_at, updated_at
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? "新聊天"
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .created_at)
            ?? 0
        updatedAt = try c.decodeIfPresent(UInt64.self, forKey: .updatedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .updated_at)
            ?? createdAt
        model = try c.decodeIfPresent(String.self, forKey: .model)
        effort = try c.decodeIfPresent(String.self, forKey: .effort)
        messages = try c.decodeIfPresent([ChatMessageView].self, forKey: .messages) ?? []
        if c.contains(.items) {
            itemsFieldPresent = true
            let lossy = (try? c.decodeIfPresent([LossyChatEventItem].self, forKey: .items)) ?? []
            items = lossy.compactMap(\.value)
        } else {
            itemsFieldPresent = false
            items = []
        }
    }

    public static func == (lhs: ChatSessionView, rhs: ChatSessionView) -> Bool {
        lhs.id == rhs.id
            && lhs.title == rhs.title
            && lhs.createdAt == rhs.createdAt
            && lhs.updatedAt == rhs.updatedAt
            && lhs.model == rhs.model
            && lhs.effort == rhs.effort
            && lhs.messages == rhs.messages
            && lhs.items == rhs.items
            && lhs.itemsFieldPresent == rhs.itemsFieldPresent
    }
}

/// Result of `chat_log_event`.
public struct ChatLogEventResult: Decodable, Equatable {
    public let id: String
    public let ordinal: Int

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decodeIfPresent(String.self, forKey: .id) ?? ""
        if let n = try c.decodeIfPresent(Int.self, forKey: .ordinal) {
            ordinal = n
        } else if let n = try c.decodeIfPresent(UInt64.self, forKey: .ordinal) {
            ordinal = Int(n)
        } else {
            ordinal = 0
        }
    }

    enum CodingKeys: String, CodingKey {
        case id, ordinal
    }
}

public struct ChatSessionSummaryView: Decodable, Equatable, Identifiable {
    public let id: String
    public let title: String
    public let createdAt: UInt64
    public let updatedAt: UInt64
    public let model: String?
    public let effort: String?
    public let messageCount: Int
    public let preview: String?

    enum CodingKeys: String, CodingKey {
        case id, title, model, effort, preview
        case createdAt, updatedAt, messageCount
        case created_at, updated_at, message_count
    }

    public init(
        id: String,
        title: String,
        createdAt: UInt64 = 0,
        updatedAt: UInt64 = 0,
        model: String? = nil,
        effort: String? = nil,
        messageCount: Int = 0,
        preview: String? = nil
    ) {
        self.id = id
        self.title = title
        self.createdAt = createdAt
        self.updatedAt = updatedAt == 0 ? createdAt : updatedAt
        self.model = model
        self.effort = effort
        self.messageCount = messageCount
        self.preview = preview
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        title = try c.decodeIfPresent(String.self, forKey: .title) ?? "新聊天"
        createdAt = try c.decodeIfPresent(UInt64.self, forKey: .createdAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .created_at)
            ?? 0
        updatedAt = try c.decodeIfPresent(UInt64.self, forKey: .updatedAt)
            ?? c.decodeIfPresent(UInt64.self, forKey: .updated_at)
            ?? createdAt
        model = try c.decodeIfPresent(String.self, forKey: .model)
        effort = try c.decodeIfPresent(String.self, forKey: .effort)
        messageCount = try c.decodeIfPresent(Int.self, forKey: .messageCount)
            ?? c.decodeIfPresent(Int.self, forKey: .message_count)
            ?? 0
        preview = try c.decodeIfPresent(String.self, forKey: .preview)
    }
}

public struct ChatCompleteResult: Decodable, Equatable {
    public let session: ChatSessionView?
    public let assistant: ChatMessageView?
    public let model: String?
    public let locality: String?
}
