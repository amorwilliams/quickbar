import Foundation

/// Stop-button visibility, in-flight state, and IPC copy for cancelling a run.
public enum AutomationCancelRunLogic {
    public static let stopTitle = "停止"
    public static let stoppingTitle = "正在停止…"
    public static let cancelledLabel = "已取消"
    public static let cancelledError = "已取消"
    public static let timeoutMessage = "停止无响应，请重试"
    public static let responseTimeout: TimeInterval = 2
    public static let ipcMethod = "automation_cancel_run"

    public enum Phase: Equatable, Sendable {
        case idle
        case stopping
    }

    /// Show 「停止」 only while a run is `running` or `needs_confirmation`.
    public static func shouldShowStop(status: String) -> Bool {
        switch AutomationRunStatusKind.from(status: status) {
        case .running, .needsConfirmation:
            return true
        default:
            return false
        }
    }

    public static func shouldShowStop(kind: AutomationRunStatusKind) -> Bool {
        kind == .running || kind == .needsConfirmation
    }

    public static func buttonTitle(phase: Phase) -> String {
        phase == .stopping ? stoppingTitle : stopTitle
    }

    public static func buttonEnabled(phase: Phase, status: String) -> Bool {
        shouldShowStop(status: status) && phase != .stopping
    }

    /// Duplicate taps while a cancel is in flight are ignored.
    public static func canTap(phase: Phase, status: String) -> Bool {
        buttonEnabled(phase: phase, status: status)
    }

    public static func beginStop(phase: Phase, status: String) -> Phase? {
        guard canTap(phase: phase, status: status) else { return nil }
        return .stopping
    }

    /// IPC returned. Success leaves the run cancelled (button hides via status).
    public static func finishSuccess(phase: Phase) -> Phase {
        _ = phase
        return .idle
    }

    public static func finishFailure(phase: Phase) -> Phase {
        _ = phase
        return .idle
    }

    /// After `responseTimeout` with no IPC reply, restore the idle clickable button.
    public static func timeoutRestore(phase: Phase) -> Phase {
        phase == .stopping ? .idle : phase
    }

    /// Backend Chinese copy is shown as-is; do not wrap with extra prefixes or codes.
    public static func userFacingError(_ error: Error) -> String {
        if let ipc = error as? IPCError {
            switch ipc {
            case .remote(let message, _):
                let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
                return trimmed.isEmpty ? message : trimmed
            case .notRunning, .timeout, .transport, .decoding, .cancelled:
                return ipc.errorDescription ?? timeoutMessage
            }
        }
        let raw = error.localizedDescription.trimmingCharacters(in: .whitespacesAndNewlines)
        return raw.isEmpty ? timeoutMessage : raw
    }

    public static func cancelledRun(_ run: AutomationRunView) -> AutomationRunView {
        AutomationRunView(
            runId: run.runId,
            automationId: run.automationId,
            status: "cancelled",
            prompt: run.prompt,
            outputSummary: run.outputSummary,
            error: cancelledError,
            triggeredAt: run.triggeredAt,
            startedAt: run.startedAt,
            endedAt: run.endedAt ?? UInt64(Date().timeIntervalSince1970 * 1000),
            manual: run.manual,
            capabilityCalls: run.capabilityCalls,
            pendingConfirmations: [],
            remainingCalls: []
        )
    }
}

/// Per-run stop state machine used by the panel and unit tests.
public struct AutomationCancelRunMachine: Equatable, Sendable {
    public var phase: AutomationCancelRunLogic.Phase
    public var generation: UInt64
    public var lastError: String?

    public init(
        phase: AutomationCancelRunLogic.Phase = .idle,
        generation: UInt64 = 0,
        lastError: String? = nil
    ) {
        self.phase = phase
        self.generation = generation
        self.lastError = lastError
    }

    @discardableResult
    public mutating func tap(status: String) -> UInt64? {
        guard let next = AutomationCancelRunLogic.beginStop(phase: phase, status: status) else {
            return nil
        }
        phase = next
        generation += 1
        lastError = nil
        return generation
    }

    public mutating func succeed(generation token: UInt64) {
        guard token == generation else { return }
        phase = AutomationCancelRunLogic.finishSuccess(phase: phase)
        lastError = nil
    }

    public mutating func fail(generation token: UInt64, message: String) {
        guard token == generation else { return }
        phase = AutomationCancelRunLogic.finishFailure(phase: phase)
        lastError = message
    }

    /// Restore idle when this attempt is still in flight after 2s.
    @discardableResult
    public mutating func timeoutIfStopping(generation token: UInt64) -> Bool {
        guard token == generation, phase == .stopping else { return false }
        phase = AutomationCancelRunLogic.timeoutRestore(phase: phase)
        lastError = AutomationCancelRunLogic.timeoutMessage
        return true
    }
}
