import Foundation

/// Read-only `health_summary` IPC snapshot for Settings → 维护.
public struct HealthSummary: Decodable, Equatable, Sendable {
    public var daemon: HealthDaemonInfo
    public var db: HealthDatabaseInfo
    public var automation: HealthAutomationInfo
    public var engines: HealthEngineInfo
    public var problems: [String]

    public init(
        daemon: HealthDaemonInfo = HealthDaemonInfo(),
        db: HealthDatabaseInfo = HealthDatabaseInfo(),
        automation: HealthAutomationInfo = HealthAutomationInfo(),
        engines: HealthEngineInfo = HealthEngineInfo(),
        problems: [String] = []
    ) {
        self.daemon = daemon
        self.db = db
        self.automation = automation
        self.engines = engines
        self.problems = problems
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        daemon = try c.decodeIfPresent(HealthDaemonInfo.self, forKey: .daemon) ?? HealthDaemonInfo()
        db = try c.decodeIfPresent(HealthDatabaseInfo.self, forKey: .db) ?? HealthDatabaseInfo()
        automation = try c.decodeIfPresent(HealthAutomationInfo.self, forKey: .automation)
            ?? HealthAutomationInfo()
        engines = try c.decodeIfPresent(HealthEngineInfo.self, forKey: .engines) ?? HealthEngineInfo()
        problems = try c.decodeIfPresent([String].self, forKey: .problems) ?? []
    }

    enum CodingKeys: String, CodingKey {
        case daemon, db, automation, engines, problems
    }
}

public struct HealthDaemonInfo: Decodable, Equatable, Sendable {
    public var pid: Int?
    public var version: String?
    public var uptimeSecs: UInt64?
    public var protocolVersion: Int?

    public init(
        pid: Int? = nil,
        version: String? = nil,
        uptimeSecs: UInt64? = nil,
        protocolVersion: Int? = nil
    ) {
        self.pid = pid
        self.version = version
        self.uptimeSecs = uptimeSecs
        self.protocolVersion = protocolVersion
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        pid = try c.decodeIfPresent(Int.self, forKey: .pid)
        version = try c.decodeIfPresent(String.self, forKey: .version)
        uptimeSecs = try c.decodeIfPresent(UInt64.self, forKey: .uptimeSecs)
        protocolVersion = try c.decodeIfPresent(Int.self, forKey: .protocolVersion)
    }

    enum CodingKeys: String, CodingKey {
        case pid, version, uptimeSecs
        case protocolVersion = "protocol"
    }
}

public struct HealthDatabaseInfo: Decodable, Equatable, Sendable {
    public var path: String?
    public var schema: Int?
    public var sizeBytes: UInt64?
    public var rows: HealthDatabaseRows

    public init(
        path: String? = nil,
        schema: Int? = nil,
        sizeBytes: UInt64? = nil,
        rows: HealthDatabaseRows = HealthDatabaseRows()
    ) {
        self.path = path
        self.schema = schema
        self.sizeBytes = sizeBytes
        self.rows = rows
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decodeIfPresent(String.self, forKey: .path)
        schema = try c.decodeIfPresent(Int.self, forKey: .schema)
        sizeBytes = try c.decodeIfPresent(UInt64.self, forKey: .sizeBytes)
        rows = try c.decodeIfPresent(HealthDatabaseRows.self, forKey: .rows) ?? HealthDatabaseRows()
    }

    enum CodingKeys: String, CodingKey {
        case path, schema, sizeBytes, rows
    }
}

public struct HealthDatabaseRows: Decodable, Equatable, Sendable {
    public var automations: Int?
    public var runs: Int?
    public var chatSessions: Int?
    public var chatMessages: Int?
    public var auditLog: Int?
    public var confirmationTokens: Int?

    public init(
        automations: Int? = nil,
        runs: Int? = nil,
        chatSessions: Int? = nil,
        chatMessages: Int? = nil,
        auditLog: Int? = nil,
        confirmationTokens: Int? = nil
    ) {
        self.automations = automations
        self.runs = runs
        self.chatSessions = chatSessions
        self.chatMessages = chatMessages
        self.auditLog = auditLog
        self.confirmationTokens = confirmationTokens
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        automations = try c.decodeIfPresent(Int.self, forKey: .automations)
        runs = try c.decodeIfPresent(Int.self, forKey: .runs)
        chatSessions = try c.decodeIfPresent(Int.self, forKey: .chatSessions)
        chatMessages = try c.decodeIfPresent(Int.self, forKey: .chatMessages)
        auditLog = try c.decodeIfPresent(Int.self, forKey: .auditLog)
        confirmationTokens = try c.decodeIfPresent(Int.self, forKey: .confirmationTokens)
    }

    enum CodingKeys: String, CodingKey {
        case automations, runs
        case chatSessions = "chat_sessions"
        case chatMessages = "chat_messages"
        case auditLog = "audit_log"
        case confirmationTokens = "confirmation_tokens"
    }
}

public struct HealthAutomationInfo: Decodable, Equatable, Sendable {
    public var enabled: Int?
    public var needsConfirmation: Int?
    public var expiredPending: Int?
    public var lastRunAt: UInt64?

    public init(
        enabled: Int? = nil,
        needsConfirmation: Int? = nil,
        expiredPending: Int? = nil,
        lastRunAt: UInt64? = nil
    ) {
        self.enabled = enabled
        self.needsConfirmation = needsConfirmation
        self.expiredPending = expiredPending
        self.lastRunAt = lastRunAt
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        enabled = try c.decodeIfPresent(Int.self, forKey: .enabled)
        needsConfirmation = try c.decodeIfPresent(Int.self, forKey: .needsConfirmation)
        expiredPending = try c.decodeIfPresent(Int.self, forKey: .expiredPending)
        lastRunAt = try c.decodeIfPresent(UInt64.self, forKey: .lastRunAt)
    }

    enum CodingKeys: String, CodingKey {
        case enabled, needsConfirmation, expiredPending, lastRunAt
    }
}

public struct HealthEngineInfo: Decodable, Equatable, Sendable {
    public var splash: String
    public var ollama: String

    public init(splash: String = "unknown", ollama: String = "unknown") {
        self.splash = splash
        self.ollama = ollama
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        splash = try c.decodeIfPresent(String.self, forKey: .splash) ?? "unknown"
        ollama = try c.decodeIfPresent(String.self, forKey: .ollama) ?? "unknown"
    }

    enum CodingKeys: String, CodingKey {
        case splash, ollama
    }
}
