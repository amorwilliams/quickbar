import Foundation

/// Long-lived subscribe connection that yields daemon event frames.
public final class EventStream: @unchecked Sendable {
    public struct Configuration: Sendable {
        public var socketPath: String
        public var events: [String]
        public var connectTimeout: TimeInterval
        public var writeTimeout: TimeInterval
        public var readTimeout: TimeInterval
        /// Optional fixed delay table (tests). Empty → exponential 0.5s…15s.
        public var backoff: [TimeInterval]

        public init(
            socketPath: String = QuickbarPaths.socketPath(),
            events: [String] = [
                "tools-changed",
                "status-changed",
                "prefs-changed",
                "creator-event",
                "creator-changed",
                "ollama-pull-progress",
                "automation-run-started",
                "automation-run-finished",
            ],
            connectTimeout: TimeInterval = 1,
            writeTimeout: TimeInterval = 5,
            readTimeout: TimeInterval = 60,
            backoff: [TimeInterval] = []
        ) {
            self.socketPath = socketPath
            self.events = events
            self.connectTimeout = connectTimeout
            self.writeTimeout = writeTimeout
            self.readTimeout = readTimeout
            self.backoff = backoff
        }
    }

    public private(set) var configuration: Configuration
    private let lock = NSLock()
    private var running = false
    private var stopRequested = false
    private var worker: Thread?
    private var handlers: [(EventFrame) -> Void] = []
    private var reconnectHandlers: [() -> Void] = []
    private var connectionHandlers: [(EventStreamConnectionPhase) -> Void] = []
    /// Single-flight: only the worker thread attaches / reconnects.
    private var connectInFlight = false
    private var lastPhase: EventStreamConnectionPhase = .idle

    public init(configuration: Configuration = Configuration()) {
        self.configuration = configuration
    }

    public func updateSocketPath(_ path: String) {
        lock.lock()
        configuration.socketPath = path
        lock.unlock()
    }

    public func onEvent(_ handler: @escaping (EventFrame) -> Void) {
        lock.lock()
        handlers.append(handler)
        lock.unlock()
    }

    public func onReconnect(_ handler: @escaping () -> Void) {
        lock.lock()
        reconnectHandlers.append(handler)
        lock.unlock()
    }

    public func onConnectionChange(_ handler: @escaping (EventStreamConnectionPhase) -> Void) {
        lock.lock()
        connectionHandlers.append(handler)
        lock.unlock()
    }

    public var events: AsyncStream<EventFrame> {
        AsyncStream { continuation in
            let box = HandlerBox(continuation)
            self.onEvent { frame in
                box.yield(frame)
            }
            continuation.onTermination = { _ in
                box.finish()
            }
        }
    }

    public func start() {
        lock.lock()
        defer { lock.unlock() }
        guard !running else { return }
        running = true
        stopRequested = false
        let thread = Thread { [weak self] in
            self?.runLoop()
        }
        thread.name = "QuickbarEventStream"
        thread.qualityOfService = .utility
        worker = thread
        thread.start()
    }

    public func stop() {
        lock.lock()
        stopRequested = true
        running = false
        lock.unlock()
    }

    private func shouldStop() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return stopRequested
    }

    private func runLoop() {
        var backoff = EventStreamReconnectBackoff()
        var overrideIndex = 0
        var hadSession = false
        while !shouldStop() {
            lock.lock()
            if connectInFlight {
                lock.unlock()
                Thread.sleep(forTimeInterval: 0.05)
                continue
            }
            connectInFlight = true
            lock.unlock()

            emitPhase(hadSession ? .reconnecting : .connecting)
            do {
                try attachOnce(isReconnect: hadSession) {
                    backoff.reset()
                    overrideIndex = 0
                }
                lock.lock()
                connectInFlight = false
                lock.unlock()
                // Clean exit (stop requested during read loop).
                break
            } catch {
                hadSession = true
                lock.lock()
                connectInFlight = false
                lock.unlock()
                emitPhase(.disconnected)
                if shouldStop() { break }
                emitPhase(.reconnecting)
                let delay = nextDelay(backoff: &backoff, overrideIndex: &overrideIndex)
                NSLog("quickbar event-stream: disconnected, retry in %.1fs", delay)
                sleepInterruptible(delay)
            }
        }
        emitPhase(.idle)
        lock.lock()
        running = false
        connectInFlight = false
        lock.unlock()
    }

    private func nextDelay(
        backoff: inout EventStreamReconnectBackoff,
        overrideIndex: inout Int
    ) -> TimeInterval {
        lock.lock()
        let table = configuration.backoff
        lock.unlock()
        if table.isEmpty {
            return backoff.nextDelay()
        }
        let delay = table[min(overrideIndex, table.count - 1)]
        overrideIndex += 1
        _ = backoff.nextDelay()
        return delay
    }

    private func sleepInterruptible(_ delay: TimeInterval) {
        let deadline = Date().addingTimeInterval(delay)
        while Date() < deadline {
            if shouldStop() { return }
            Thread.sleep(forTimeInterval: min(0.05, deadline.timeIntervalSinceNow))
        }
    }

    private func attachOnce(isReconnect: Bool, onSubscribed: () -> Void) throws {
        let cfg: Configuration
        lock.lock()
        cfg = configuration
        lock.unlock()

        let sock = UnixSocket()
        defer { sock.close() }
        try sock.connect(path: cfg.socketPath, timeout: cfg.connectTimeout)

        let id = UUID().uuidString
        let request: [String: Any] = [
            "id": id,
            "method": "subscribe",
            "params": ["events": cfg.events],
        ]
        let data = try JSONSerialization.data(withJSONObject: request)
        guard let line = String(data: data, encoding: .utf8) else {
            throw IPCError.decoding("subscribe UTF-8")
        }
        try sock.writeLine(line, timeout: cfg.writeTimeout)

        let ack = try sock.readLine(timeout: cfg.connectTimeout)
        guard let ackData = ack.data(using: .utf8),
              let ackObj = try JSONSerialization.jsonObject(with: ackData) as? [String: Any],
              (ackObj["ok"] as? Bool) == true
        else {
            throw IPCError.remote("subscribe failed", code: nil)
        }

        onSubscribed()
        emitPhase(.connected)
        if isReconnect {
            NSLog("quickbar event-stream: reconnected, resubscribed")
            emitReconnect()
        }

        while !shouldStop() {
            let frameLine = try sock.readLine(timeout: cfg.readTimeout)
            guard let frameData = frameLine.data(using: .utf8) else { continue }
            if let obj = try? JSONSerialization.jsonObject(with: frameData) as? [String: Any],
               obj["event"] == nil,
               obj["ok"] != nil {
                // stray response — ignore
                continue
            }
            let frame = try JSONDecoder().decode(EventFrame.self, from: frameData)
            emit(frame)
        }
    }

    private func emit(_ frame: EventFrame) {
        lock.lock()
        let copy = handlers
        lock.unlock()
        for h in copy {
            h(frame)
        }
    }

    private func emitReconnect() {
        lock.lock()
        let copy = reconnectHandlers
        lock.unlock()
        for h in copy {
            h()
        }
    }

    private func emitPhase(_ phase: EventStreamConnectionPhase) {
        lock.lock()
        lastPhase = phase
        let copy = connectionHandlers
        lock.unlock()
        for h in copy {
            h(phase)
        }
    }

    private final class HandlerBox: @unchecked Sendable {
        private var continuation: AsyncStream<EventFrame>.Continuation?
        init(_ c: AsyncStream<EventFrame>.Continuation) { continuation = c }
        func yield(_ f: EventFrame) { continuation?.yield(f) }
        func finish() { continuation?.finish(); continuation = nil }
    }
}
