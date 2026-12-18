import Darwin
import Foundation

public enum DaemonStatus: Equatable, Sendable {
    case stopped
    case starting
    case running(pid: Int32?)
    case reconnecting
    case failed(String)
}

public final class DaemonController: @unchecked Sendable {
    public struct Configuration: Sendable {
        public var daemonPath: String?
        public var dataDir: String?
        public var readyTimeout: TimeInterval
        public var pingInterval: TimeInterval

        public init(
            daemonPath: String? = nil,
            dataDir: String? = nil,
            readyTimeout: TimeInterval = 8,
            pingInterval: TimeInterval = 5
        ) {
            self.daemonPath = daemonPath
            self.dataDir = dataDir
            self.readyTimeout = readyTimeout
            self.pingInterval = pingInterval
        }
    }

    public private(set) var configuration: Configuration
    public private(set) var status: DaemonStatus = .stopped
    public private(set) var launchedByUs = false

    private let lock = NSLock()
    private var process: Process?
    private var monitorTimer: DispatchSourceTimer?
    private var statusHandlers: [(DaemonStatus) -> Void] = []
    private var ipc: IPCClient
    private var stopping = false
    private var starting = false
    private let startLock = NSLock()

    public var client: IPCClient { ipc }

    public init(configuration: Configuration = Configuration()) {
        self.configuration = configuration
        var env = ProcessInfo.processInfo.environment
        if let data = configuration.dataDir {
            env["QUICKBAR_DATA"] = data
        }
        let socket = QuickbarPaths.socketPath(env: env)
        self.ipc = IPCClient(configuration: IPCClientConfiguration(socketPath: socket))
    }

    public func onStatusChange(_ handler: @escaping (DaemonStatus) -> Void) {
        lock.lock()
        statusHandlers.append(handler)
        lock.unlock()
    }

    public func startIfNeeded() async throws {
        startLock.lock()
        if starting {
            startLock.unlock()
            return
        }
        starting = true
        startLock.unlock()
        defer {
            startLock.lock()
            starting = false
            startLock.unlock()
        }
        stopping = false
        publish(.starting)
        if await pingWithRetry() {
            launchedByUs = false
            publish(.running(pid: readRuntimePid()))
            startMonitor()
            return
        }

        // A recorded-but-unresponsive daemon from an older launch would stay
        // orphaned forever once the socket is replaced; terminate it first.
        if let pid = readRuntimePid(), pid > 0, pid != getpid(), isProcessAlive(pid) {
            _ = Darwin.kill(pid, SIGTERM)
            let deadline = Date().addingTimeInterval(0.8)
            while Date() < deadline && isProcessAlive(pid) {
                try? await Task.sleep(nanoseconds: 50_000_000)
            }
            if isProcessAlive(pid) {
                _ = Darwin.kill(pid, SIGKILL)
            }
        }
        stopOwnedProcess()

        let path = try resolveDaemonPath()
        try launch(path: path)

        let deadline = Date().addingTimeInterval(configuration.readyTimeout)
        while Date() < deadline {
            if await pingOK(timeout: 0.4) {
                launchedByUs = true
                publish(.running(pid: readRuntimePid()))
                startMonitor()
                return
            }
            try await Task.sleep(nanoseconds: 200_000_000)
        }
        let reason =
            "daemon did not become ready within \(configuration.readyTimeout)s（若模型目录在可移除卷上，请先授权「可移除卷」访问）"
        publish(.failed(reason))
        throw IPCError.notRunning
    }

    public func stop() async {
        stopping = true
        stopMonitor()
        if launchedByUs {
            do {
                try await ipc.shutdown()
            } catch {
                process?.terminate()
            }
            process?.waitUntilExit()
            process = nil
        }
        launchedByUs = false
        publish(.stopped)
    }

    public func resolveDaemonPath() throws -> String {
        if let override = configuration.daemonPath ?? ProcessInfo.processInfo.environment["QUICKBAR_DAEMON_PATH"],
           !override.isEmpty {
            guard FileManager.default.isExecutableFile(atPath: override) else {
                throw IPCError.transport("QUICKBAR_DAEMON_PATH not executable: \(override)")
            }
            return override
        }

        let bundle = Bundle.main.bundleURL
        let inBundle = bundle
            .appendingPathComponent("Contents/MacOS/quickbar-daemon")
            .path
        if FileManager.default.isExecutableFile(atPath: inBundle) {
            return inBundle
        }

        // Dev fallbacks: next to executable, then cargo debug/release targets.
        let exeDir = Bundle.main.executableURL?.deletingLastPathComponent()
        let candidates: [String] = [
            exeDir?.appendingPathComponent("quickbar-daemon").path,
            "rust/target/debug/quickbar-daemon",
            "rust/target/release/quickbar-daemon",
            "target/debug/quickbar-daemon",
            "target/release/quickbar-daemon",
        ].compactMap { $0 }

        let cwd = FileManager.default.currentDirectoryPath
        for rel in candidates {
            let path = (rel as NSString).isAbsolutePath ? rel : (cwd as NSString).appendingPathComponent(rel)
            if FileManager.default.isExecutableFile(atPath: path) {
                return path
            }
        }

        // Walk up from cwd looking for rust/target/debug/quickbar-daemon
        var dir = URL(fileURLWithPath: cwd)
        for _ in 0..<6 {
            for rel in ["rust/target/debug/quickbar-daemon", "target/debug/quickbar-daemon"] {
                let candidate = dir.appendingPathComponent(rel).path
                if FileManager.default.isExecutableFile(atPath: candidate) {
                    return candidate
                }
            }
            let parent = dir.deletingLastPathComponent()
            if parent.path == dir.path { break }
            dir = parent
        }

        throw IPCError.transport("quickbar-daemon not found (set QUICKBAR_DAEMON_PATH)")
    }

    private func launch(path: String) throws {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: path)
        var env = ProcessInfo.processInfo.environment
        if let data = configuration.dataDir ?? env["QUICKBAR_DATA"] {
            env["QUICKBAR_DATA"] = data
        }
        proc.environment = env
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        proc.terminationHandler = { [weak self, weak proc] _ in
            guard let self, let proc else { return }
            guard self.stopping == false else { return }
            self.lock.lock()
            let isCurrent = self.process === proc
            self.lock.unlock()
            guard isCurrent else { return }
            self.publish(.reconnecting)
            Task {
                try? await Task.sleep(nanoseconds: 500_000_000)
                try? await self.startIfNeeded()
            }
        }
        try proc.run()
        lock.lock()
        process = proc
        lock.unlock()
    }

    private func pingOK(timeout: TimeInterval) async -> Bool {
        do {
            let _: PingResult = try await ipc.ping(timeout: timeout)
            return true
        } catch {
            return false
        }
    }

    private func pingWithRetry(attempts: Int = 3) async -> Bool {
        for attempt in 0..<attempts {
            if await pingOK(timeout: 0.45) { return true }
            if attempt < attempts - 1 {
                try? await Task.sleep(nanoseconds: 150_000_000)
            }
        }
        return false
    }

    private func isProcessAlive(_ pid: Int32) -> Bool {
        guard pid > 0 else { return false }
        return Darwin.kill(pid, 0) == 0
    }

    private func stopOwnedProcess() {
        lock.lock()
        let old = process
        process = nil
        lock.unlock()
        guard let old, old.isRunning else { return }
        old.terminate()
        let deadline = Date().addingTimeInterval(0.5)
        while old.isRunning && Date() < deadline {
            Thread.sleep(forTimeInterval: 0.02)
        }
        if old.isRunning {
            Darwin.kill(old.processIdentifier, SIGKILL)
        }
    }

    private func readRuntimePid() -> Int32? {
        let env = ipcEnv()
        let url = QuickbarPaths.runtimePath(env: env)
        guard let data = try? Data(contentsOf: url),
              let info = try? JSONDecoder().decode(RuntimeInfo.self, from: data),
              let pid = info.pid
        else { return nil }
        return Int32(pid)
    }

    private func ipcEnv() -> [String: String] {
        var env = ProcessInfo.processInfo.environment
        if let data = configuration.dataDir {
            env["QUICKBAR_DATA"] = data
        }
        return env
    }

    private func startMonitor() {
        stopMonitor()
        let timer = DispatchSource.makeTimerSource(queue: DispatchQueue.global(qos: .utility))
        timer.schedule(deadline: .now() + configuration.pingInterval, repeating: configuration.pingInterval)
        timer.setEventHandler { [weak self] in
            guard let self, !self.stopping else { return }
            Task {
                if await self.pingWithRetry() {
                    self.publish(.running(pid: self.readRuntimePid()))
                } else if !self.stopping {
                    self.publish(.reconnecting)
                    try? await self.startIfNeeded()
                }
            }
        }
        monitorTimer = timer
        timer.resume()
    }

    private func stopMonitor() {
        monitorTimer?.cancel()
        monitorTimer = nil
    }

    private func publish(_ status: DaemonStatus) {
        lock.lock()
        self.status = status
        let handlers = statusHandlers
        lock.unlock()
        for h in handlers {
            DispatchQueue.main.async { h(status) }
        }
    }
}
