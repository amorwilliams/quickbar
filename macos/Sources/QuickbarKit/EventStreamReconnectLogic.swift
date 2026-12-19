import Foundation

/// Exponential reconnect delay: 0.5s, 1s, 2s, 4s, … capped at 15s.
public struct EventStreamReconnectBackoff: Equatable, Sendable {
    public static let initialDelay: TimeInterval = 0.5
    public static let multiplier: Double = 2
    public static let maxDelay: TimeInterval = 15

    /// Number of failed attempts already consumed. Reset after a successful subscribe.
    public private(set) var attempt: Int

    public init(attempt: Int = 0) {
        self.attempt = max(0, attempt)
    }

    /// Delay for a zero-based attempt index without mutating state.
    public static func delay(forAttempt attempt: Int) -> TimeInterval {
        let index = max(0, attempt)
        let raw = initialDelay * pow(multiplier, Double(index))
        return min(raw, maxDelay)
    }

    /// First five delays plus the capped plateau, for tests and evidence dumps.
    public static func previewDelays(count: Int = 8) -> [TimeInterval] {
        (0..<max(0, count)).map { delay(forAttempt: $0) }
    }

    public mutating func nextDelay() -> TimeInterval {
        let delay = Self.delay(forAttempt: attempt)
        attempt += 1
        return delay
    }

    public mutating func reset() {
        attempt = 0
    }
}

/// Connection phases published by `EventStream`.
public enum EventStreamConnectionPhase: String, Equatable, Sendable {
    case idle
    case connecting
    case connected
    case disconnected
    case reconnecting
}

/// Banner copy + visibility for the Spotlight panel while the event stream drops.
public struct EventStreamBannerMachine: Equatable, Sendable {
    public enum Phase: String, Equatable, Sendable {
        case hidden
        case disconnected
        case reconnecting
        case connected
    }

    public enum Event: Equatable, Sendable {
        case disconnected
        case reconnecting
        case connected
        case flashElapsed
        case stopped
    }

    public static let disconnectedCopy = "与后台服务断开，正在重连…"
    public static let reconnectingCopy = "与后台服务断开，正在重连…"
    public static let connectedCopy = "已重新连接"
    public static let connectedVisibleDuration: TimeInterval = 1.5

    public private(set) var phase: Phase
    /// True after the stream has been up at least once; first paint stays quiet.
    public private(set) var hadConnected: Bool
    /// True while recovering from a drop; next success flashes 「已重新连接」.
    public private(set) var recovering: Bool

    public init(
        phase: Phase = .hidden,
        hadConnected: Bool = false,
        recovering: Bool = false
    ) {
        self.phase = phase
        self.hadConnected = hadConnected
        self.recovering = recovering
    }

    public var message: String? {
        switch phase {
        case .hidden:
            return nil
        case .disconnected, .reconnecting:
            return Self.reconnectingCopy
        case .connected:
            return Self.connectedCopy
        }
    }

    public var isVisible: Bool { message != nil }

    /// Seconds the current message should stay on screen; `nil` means sticky until the next event.
    public var visibleDuration: TimeInterval? {
        phase == .connected ? Self.connectedVisibleDuration : nil
    }

    public mutating func handle(_ event: Event) {
        switch event {
        case .disconnected:
            recovering = true
            phase = .disconnected
        case .reconnecting:
            recovering = true
            phase = .reconnecting
        case .connected:
            if recovering {
                phase = .connected
            } else {
                phase = .hidden
            }
            hadConnected = true
            recovering = false
        case .flashElapsed:
            if phase == .connected {
                phase = .hidden
            }
        case .stopped:
            phase = .hidden
            recovering = false
        }
    }

    /// Drive the machine from an `EventStream` phase.
    public mutating func apply(connection: EventStreamConnectionPhase) {
        switch connection {
        case .idle:
            handle(.stopped)
        case .connecting:
            if hadConnected || recovering {
                handle(.reconnecting)
            }
        case .disconnected:
            handle(.disconnected)
        case .reconnecting:
            handle(.reconnecting)
        case .connected:
            handle(.connected)
        }
    }

    /// Text dump used by fixture / evidence exporters.
    public func exportLine() -> String {
        let copy = message ?? ""
        let duration = visibleDuration.map { String(format: "%.1fs", $0) } ?? "-"
        return "phase=\(phase.rawValue) visible=\(isVisible) message=\(copy) duration=\(duration)"
    }
}

/// What to refresh after the event stream comes back.
public enum EventStreamRefreshLogic {
    /// Streaming chat must keep the in-flight transcript; only status fields update.
    public static func shouldReplaceChatTranscript(streaming: Bool) -> Bool {
        !streaming
    }

    public static func refreshTargets(chatStreaming: Bool) -> [String] {
        var targets = ["automations", "automation-latest-runs", "chat-runtime-status"]
        if shouldReplaceChatTranscript(streaming: chatStreaming) {
            targets.append("chat-session")
        } else {
            targets.append("chat-status-only")
        }
        return targets
    }
}
