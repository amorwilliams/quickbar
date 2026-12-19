import Foundation

/// One recorded `panel_open` sample ready to send over IPC.
public struct PanelOpenPerfSample: Equatable, Sendable {
    public var durationMs: Int
    public var detail: String

    public init(durationMs: Int, detail: String) {
        self.durationMs = durationMs
        self.detail = detail
    }
}

/// Pure first-frame gate: one sample per open; cancel / fail / duplicate probes record nothing.
public struct PanelOpenPerfMachine: Equatable, Sendable {
    public enum Phase: Equatable, Sendable {
        case idle
        case pending
        case recorded
        case cancelled
        case failed
    }

    public private(set) var phase: Phase = .idle
    public private(set) var token: UInt64 = 0
    public private(set) var startedAt: TimeInterval = 0
    public private(set) var detail: String = ""

    public init() {}

    /// Begin timing a panel open. A new start replaces any in-flight probe.
    public mutating func start(token: UInt64, startedAt: TimeInterval, detail: String) {
        self.token = token
        self.startedAt = startedAt
        self.detail = detail
        self.phase = .pending
    }

    /// Hide / dismiss / superseded show before the first visible frame.
    public mutating func cancel() {
        guard phase == .pending else { return }
        phase = .cancelled
    }

    /// Reveal did not produce a visible window.
    public mutating func fail() {
        guard phase == .pending else { return }
        phase = .failed
    }

    public func isPending(token: UInt64) -> Bool {
        phase == .pending && self.token == token
    }

    /// Accept the first frame only when the matching open is still pending and the window is visible.
    /// A second probe, a cancelled open, or a failed reveal yields `nil` and does not record.
    public mutating func completeFirstFrame(
        token: UInt64,
        windowVisible: Bool,
        now: TimeInterval
    ) -> PanelOpenPerfSample? {
        guard phase == .pending, self.token == token else { return nil }
        guard windowVisible else { return nil }
        phase = .recorded
        return PanelOpenPerfSample(
            durationMs: PanelOpenPerfLogic.durationMs(from: startedAt, to: now),
            detail: detail
        )
    }
}

/// Panel-open sampling helpers: detail strings, duration rounding, maintenance copy.
public enum PanelOpenPerfLogic {
    public static let kind = "panel_open"
    public static let latencyTitle = "面板打开延迟"
    public static let noSamplesCopy = "暂无采样"

    /// Capsule chrome uses `"capsule"`; every other open uses `"tab:<name>"`.
    public static func detail(tabName: String, capsule: Bool) -> String {
        if capsule { return "capsule" }
        let name = tabName.trimmingCharacters(in: .whitespacesAndNewlines)
        return "tab:\(name.isEmpty ? "tools" : name)"
    }

    /// Tools tab in collapsed mode is the capsule first paint.
    public static func isCapsuleOpen(tabName: String, toolsMode: String) -> Bool {
        tabName == "tools" && toolsMode == "collapsed"
    }

    /// IPC `durationMs` must be an integer `> 0`. Sub-millisecond opens round up to 1.
    public static func durationMs(from start: TimeInterval, to end: TimeInterval) -> Int {
        let elapsedMs = (end - start) * 1000.0
        guard elapsedMs.isFinite, elapsedMs > 0 else { return 1 }
        return max(1, Int(elapsedMs.rounded()))
    }

    /// Maintenance row value: `12 ms / 34 ms`, or `暂无采样` when either percentile is missing.
    public static func formatLatency(p50: Int?, p95: Int?) -> String {
        guard let p50, let p95 else { return noSamplesCopy }
        return "\(p50) ms / \(p95) ms"
    }
}
