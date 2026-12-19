import Foundation

/// Chat against configured Agent Providers (Pi today).
/// Splash/Ollama OpenAI HTTP endpoints are not App AI providers; when Pi lists
/// splash/ollama models they are invoked via `pi --print`.
public final class ChatClient: @unchecked Sendable {
    public enum Provider: String, CaseIterable, Sendable {
        case pi
        /// Legacy aliases kept for error-mapping / recovery UI only.
        case splash
        case ollama

        /// OpenAI-compatible base used only to probe local model *services*
        /// (Splash/Ollama tools). App AI chat never POSTs here.
        public var probeBaseURL: URL? {
            switch self {
            case .splash: return URL(string: "http://127.0.0.1:11435/v1")
            case .ollama: return URL(string: "http://127.0.0.1:11434/v1")
            case .pi: return nil
            }
        }

        public var locality: String {
            switch self {
            case .splash, .ollama: return "本地"
            case .pi: return "Pi"
            }
        }
    }

    public struct StreamError: Error, LocalizedError {
        public let message: String
        public var errorDescription: String? { message }
        public init(_ message: String) { self.message = message }
    }

    public struct ResolvedRoute: Equatable, Sendable {
        public let provider: Provider
        public let nestedProvider: String
        public let model: String
        public let storageLabel: String
        public let locality: String

        public init(
            provider: Provider,
            nestedProvider: String,
            model: String,
            storageLabel: String,
            locality: String
        ) {
            self.provider = provider
            self.nestedProvider = nestedProvider
            self.model = model
            self.storageLabel = storageLabel
            self.locality = locality
        }
    }

    private var sessionTask: Task<Void, Never>?
    private var piProcess: Process?
    private let session: URLSession
    private let lock = NSLock()

    public init(session: URLSession = .shared) {
        self.session = session
    }

    /// Probe whether a local Splash/Ollama *service* answers `/v1/models`.
    /// Not used as an App AI provider path.
    public func listModels(provider: Provider, timeout: TimeInterval = 2) async throws -> [String] {
        guard let base = provider.probeBaseURL else {
            throw StreamError("Pi 模型列表请通过设置 / get_default_llm_model 获取")
        }
        let url = base.appendingPathComponent("models")
        var request = URLRequest(url: url)
        request.timeoutInterval = timeout
        let (data, response) = try await session.data(for: request)
        if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw StreamError("HTTP \(http.statusCode) listing \(provider.rawValue) models")
        }
        return Self.parseOpenAIModelIds(from: data)
    }

    public func cancel() {
        sessionTask?.cancel()
        sessionTask = nil
        lock.lock()
        let proc = piProcess
        piProcess = nil
        lock.unlock()
        if let proc, proc.isRunning {
            proc.terminate()
        }
    }

    /// Legacy placeholders that must never be sent as request models.
    public static func isPlaceholderModel(_ model: String) -> Bool {
        switch model.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() {
        case "", "local", "local/default", "default", "llama3.2", "llama3.2:latest",
             "splash/local/default":
            return true
        default:
            return false
        }
    }

    public static func isEmbeddingModel(_ id: String) -> Bool {
        let lower = id.lowercased()
        return lower.contains("embed")
            || lower.contains("bge-")
            || lower.contains("bge_")
            || lower.hasPrefix("bge")
            || lower.contains("nomic-embed")
            || lower.contains("minilm")
    }

    public static func parseOpenAIModelIds(from data: Data) -> [String] {
        guard let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              let arr = obj["data"] as? [[String: Any]]
        else { return [] }
        return arr.compactMap { item in
            guard let id = item["id"] as? String else { return nil }
            let trimmed = id.trimmingCharacters(in: .whitespacesAndNewlines)
            return trimmed.isEmpty ? nil : trimmed
        }
    }

    public static func scoreChatModel(_ id: String) -> Int {
        let lower = id.lowercased()
        if isEmbeddingModel(lower) { return -1000 }
        var score = 10
        if lower.contains("qwen4") { score += 50 }
        else if lower.contains("qwen3") || lower.contains("qwen") { score += 30 }
        else if lower.contains("llama") { score += 5 }
        score += min(lower.count, 40) / 10
        return score
    }

    public static func matchDiscoveredModel(ids: [String], preferred: String) -> String? {
        var pref = preferred.trimmingCharacters(in: .whitespacesAndNewlines)
        if pref.hasPrefix("splash/") { pref = String(pref.dropFirst("splash/".count)) }
        if pref.hasPrefix("ollama/") { pref = String(pref.dropFirst("ollama/".count)) }
        if pref.hasPrefix("ollama:") { pref = String(pref.dropFirst("ollama:".count)) }
        if pref.isEmpty || isPlaceholderModel(pref) { return nil }
        if let hit = ids.first(where: { $0 == pref }) { return hit }
        let prefL = pref.lowercased()
        if let hit = ids.first(where: { $0.lowercased() == prefL }) { return hit }
        var best: (Int, String)?
        for id in ids where !isEmbeddingModel(id) {
            let idL = id.lowercased()
            let ok = idL == prefL || idL.hasPrefix(prefL) || (prefL.count >= 4 && idL.contains(prefL))
            guard ok else { continue }
            let s = scoreChatModel(id)
            if best.map({ s > $0.0 }) ?? true {
                best = (s, id)
            }
        }
        return best?.1
    }

    public static func pickChatModel(from ids: [String], preferred: String? = nil) -> String? {
        let chatIds = ids.filter { !isEmbeddingModel($0) }
        guard !chatIds.isEmpty else { return nil }
        if let preferred {
            if let matched = matchDiscoveredModel(ids: chatIds, preferred: preferred) {
                return matched
            }
            if !isPlaceholderModel(preferred) {
                return nil
            }
        }
        return chatIds.max(by: { scoreChatModel($0) < scoreChatModel($1) })
    }

    /// Parse `pi:provider/model` or `pi/provider/model` (model may contain `/`).
    public static func parsePiModelRef(_ raw: String) -> (provider: String, model: String)? {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        let rest: String
        if s.hasPrefix("pi:") {
            rest = String(s.dropFirst(3)).trimmingCharacters(in: .whitespacesAndNewlines)
        } else if s.hasPrefix("pi/") {
            rest = String(s.dropFirst(3)).trimmingCharacters(in: .whitespacesAndNewlines)
        } else {
            return nil
        }
        guard let slash = rest.firstIndex(of: "/") else { return nil }
        let provider = String(rest[..<slash]).trimmingCharacters(in: .whitespacesAndNewlines)
        let model = String(rest[rest.index(after: slash)...]).trimmingCharacters(in: .whitespacesAndNewlines)
        guard !provider.isEmpty, !model.isEmpty, !provider.contains("/") else { return nil }
        return (provider, model)
    }

    /// Resolve a storage / picker label to a Pi agent route.
    public static func resolveRoute(model: String) -> ResolvedRoute {
        let m = model.trimmingCharacters(in: .whitespacesAndNewlines)
        if let pi = parsePiModelRef(m) {
            let locality = (pi.provider == "splash" || pi.provider == "ollama") ? "本地" : "云端"
            return ResolvedRoute(
                provider: .pi,
                nestedProvider: pi.provider,
                model: pi.model,
                storageLabel: "pi:\(pi.provider)/\(pi.model)",
                locality: locality
            )
        }
        if m.hasPrefix("ollama/") {
            let id = String(m.dropFirst("ollama/".count))
            return ResolvedRoute(
                provider: .pi,
                nestedProvider: "ollama",
                model: id,
                storageLabel: "pi:ollama/\(id)",
                locality: "本地"
            )
        }
        if m.hasPrefix("ollama:") {
            let id = String(m.dropFirst("ollama:".count))
            return ResolvedRoute(
                provider: .pi,
                nestedProvider: "ollama",
                model: id,
                storageLabel: "pi:ollama/\(id)",
                locality: "本地"
            )
        }
        if m.hasPrefix("splash/") {
            let id = String(m.dropFirst("splash/".count))
            return ResolvedRoute(
                provider: .pi,
                nestedProvider: "splash",
                model: id,
                storageLabel: "pi:splash/\(id)",
                locality: "本地"
            )
        }
        if m.hasPrefix("local/") {
            return ResolvedRoute(
                provider: .pi,
                nestedProvider: "splash",
                model: m,
                storageLabel: "pi:splash/\(m)",
                locality: "本地"
            )
        }
        if let slash = m.firstIndex(of: "/"), !m.contains(":") {
            let provider = String(m[..<slash])
            let modelId = String(m[m.index(after: slash)...])
            if !provider.isEmpty, provider.lowercased() != "local", !modelId.isEmpty {
                let locality = (provider == "splash" || provider == "ollama") ? "本地" : "云端"
                return ResolvedRoute(
                    provider: .pi,
                    nestedProvider: provider,
                    model: modelId,
                    storageLabel: "pi:\(provider)/\(modelId)",
                    locality: locality
                )
            }
        }
        return ResolvedRoute(
            provider: .pi,
            nestedProvider: "splash",
            model: m,
            storageLabel: m.isEmpty ? "pi:splash/local/default" : "pi:splash/\(m)",
            locality: "本地"
        )
    }

    /// Legacy tuple API used by Spotlight / tests.
    public static func resolve(model: String) -> (Provider, String) {
        let route = resolveRoute(model: model)
        return (route.provider, "\(route.nestedProvider)/\(route.model)")
    }

    /// Which recovery provider chip to emphasize for a model label.
    public static func recoveryProvider(for model: String) -> Provider {
        let route = resolveRoute(model: model)
        switch route.nestedProvider {
        case "ollama": return .ollama
        case "splash": return .splash
        default: return .pi
        }
    }

    /// Discover picker labels via daemon settings; no direct Splash/Ollama HTTP.
    public func discoverChatModelLabels() async -> [String] {
        []
    }

    public func stream(
        provider: Provider,
        model: String,
        messages: [(role: String, content: String)],
        onDelta: @escaping @Sendable (String) -> Void
    ) async throws -> String {
        cancel()
        if Self.isPlaceholderModel(model) {
            throw StreamError("模型 id 无效（\(model)）：请从设置中选择已配置的 Pi 智能体模型")
        }
        let route: ResolvedRoute
        if provider == .pi, model.contains("/") {
            // `resolve` returns `nested/model` as the second tuple element.
            let parts = model.split(separator: "/", maxSplits: 1).map(String.init)
            if parts.count == 2 {
                let locality = (parts[0] == "splash" || parts[0] == "ollama") ? "本地" : "云端"
                route = ResolvedRoute(
                    provider: .pi,
                    nestedProvider: parts[0],
                    model: parts[1],
                    storageLabel: "pi:\(parts[0])/\(parts[1])",
                    locality: locality
                )
            } else {
                route = Self.resolveRoute(model: model)
            }
        } else {
            route = Self.resolveRoute(model: model)
        }
        return try await streamPi(route: route, messages: messages, onDelta: onDelta)
    }

    public func streamRoute(
        _ route: ResolvedRoute,
        messages: [(role: String, content: String)],
        appendSystemPrompt: String? = nil,
        effort: String = "default",
        onDelta: @escaping @Sendable (String) -> Void
    ) async throws -> String {
        cancel()
        if Self.isPlaceholderModel(route.model) {
            throw StreamError("模型 id 无效：请从设置中选择已配置的 Pi 智能体模型")
        }
        return try await streamPi(
            route: route,
            messages: messages,
            appendSystemPrompt: appendSystemPrompt,
            effort: effort,
            onDelta: onDelta
        )
    }

    /// Arguments used for Pi chat (tools disabled). Exposed for tests.
    public static func piChatArguments(
        nestedProvider: String,
        model: String,
        systemSnapshotPath: String,
        userPrompt: String,
        effort: String = "default"
    ) -> [String] {
        [
            "--print", "--mode", "text",
            "--no-session", "--no-tools", "--no-extensions", "--no-mcp",
            "--no-skills", "--no-context-files", "--offline",
            "--thinking", piThinkingLevel(effort),
            "--model", "\(nestedProvider)/\(model)",
            "--append-system-prompt", systemSnapshotPath,
            "--", userPrompt,
        ]
    }

    /// Map Quickbar effort labels to Pi `--thinking` levels (`default` → off,
    /// matching the previous behaviour).
    public static func piThinkingLevel(_ effort: String) -> String {
        ChatEffortOptions.piThinkingLevel(effort)
    }

    /// Resolve system prompt: explicit chat_context > message system role > fallback.
    public static func resolveAppendSystemPrompt(
        explicit: String?,
        messages: [(role: String, content: String)],
        fallback: String = ChatContextView.fallbackSystemPrompt
    ) -> String {
        if let explicit {
            let t = explicit.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty { return t }
        }
        if let system = messages.first(where: { $0.role == "system" })?.content {
            let t = system.trimmingCharacters(in: .whitespacesAndNewlines)
            if !t.isEmpty { return t }
        }
        return fallback
    }

    private func streamPi(
        route: ResolvedRoute,
        messages: [(role: String, content: String)],
        appendSystemPrompt: String? = nil,
        effort: String = "default",
        onDelta: @escaping @Sendable (String) -> Void
    ) async throws -> String {
        let bin = whichPi() ?? "pi"
        let system = Self.resolveAppendSystemPrompt(explicit: appendSystemPrompt, messages: messages)
        var transcript = ""
        for m in messages.suffix(8) where m.role != "system" {
            transcript += "\(m.role): \(m.content)\n"
        }
        let user = transcript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            ? (messages.last(where: { $0.role == "user" })?.content ?? "")
            : transcript

        let snapshot = try writeSystemSnapshot(system)
        defer { try? FileManager.default.removeItem(at: snapshot) }

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: bin)
        proc.arguments = Self.piChatArguments(
            nestedProvider: route.nestedProvider,
            model: route.model,
            systemSnapshotPath: snapshot.path,
            userPrompt: user,
            effort: effort
        )
        var env = ProcessInfo.processInfo.environment
        env["PI_OFFLINE"] = "1"
        proc.environment = env
        let out = Pipe()
        let err = Pipe()
        proc.standardOutput = out
        proc.standardError = err
        proc.standardInput = FileHandle.nullDevice

        lock.lock()
        piProcess = proc
        lock.unlock()

        do {
            try proc.run()
        } catch {
            throw StreamError("未找到 pi（请安装 pi 或检查 PATH / nvm）：\(error.localizedDescription)")
        }

        let data = out.fileHandleForReading.readDataToEndOfFile()
        let errData = err.fileHandleForReading.readDataToEndOfFile()
        proc.waitUntilExit()

        lock.lock()
        piProcess = nil
        lock.unlock()

        if Task.isCancelled {
            throw CancellationError()
        }

        if proc.terminationStatus != 0 {
            let stderr = String(data: errData, encoding: .utf8) ?? ""
            throw StreamError(mapPiStderr(stderr, route: route))
        }
        let text = (String(data: data, encoding: .utf8) ?? "")
            .trimmingCharacters(in: .whitespacesAndNewlines)
        if text.isEmpty {
            throw StreamError("Pi 模型 \(route.nestedProvider)/\(route.model) 无输出")
        }
        // Pi CLI is non-streaming; deliver as one delta so UI still updates.
        onDelta(text)
        return text
    }

    private func mapPiStderr(_ stderr: String, route: ResolvedRoute) -> String {
        let truncated = String(stderr.prefix(240))
        let lower = truncated.lowercased()
        if lower.contains("api key") || lower.contains("apikey") || lower.contains("unauthorized")
            || lower.contains("401") || lower.contains("missing key")
        {
            return "Pi 模型 \(route.nestedProvider)/\(route.model) 缺少有效密钥：请在 pi 中配置该 provider 的凭证（Quickbar 不保存 API key）"
        }
        if lower.contains("not found") || lower.contains("unknown model") {
            return "Pi 模型不存在：\(route.nestedProvider)/\(route.model)。请运行 pi --list-models 确认后重选"
        }
        if lower.contains("no such file") || lower.contains("not found") && lower.contains("pi") {
            return "未找到 pi（请安装：npm i -g @mariozechner/pi-coding-agent）"
        }
        let safe = truncated.isEmpty ? "pi 调用失败" : truncated
        return "pi exit \(safe)"
    }

    private func writeSystemSnapshot(_ system: String) throws -> URL {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("quickbar-chat", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let path = dir.appendingPathComponent("system-\(ProcessInfo.processInfo.processIdentifier).md")
        try system.data(using: .utf8)?.write(to: path, options: .atomic)
        return path
    }

    private func whichPi() -> String? {
        let path = ProcessInfo.processInfo.environment["PATH"] ?? ""
        for dir in path.split(separator: ":") {
            let cand = URL(fileURLWithPath: String(dir)).appendingPathComponent("pi").path
            if FileManager.default.isExecutableFile(atPath: cand) {
                return cand
            }
        }
        let home = FileManager.default.homeDirectoryForCurrentUser.path
        let nvmGlob = "\(home)/.nvm/versions/node"
        if let versions = try? FileManager.default.contentsOfDirectory(atPath: nvmGlob) {
            for v in versions.sorted().reversed() {
                let cand = "\(nvmGlob)/\(v)/bin/pi"
                if FileManager.default.isExecutableFile(atPath: cand) {
                    return cand
                }
            }
        }
        return nil
    }
}

/// Local JSONL helpers for unit tests (daemon owns production persistence).
public enum ChatJSONLStore {
    public static func appendLine(to file: URL, object: [String: Any]) throws {
        let data = try JSONSerialization.data(withJSONObject: object, options: [])
        guard var line = String(data: data, encoding: .utf8) else {
            throw ChatClient.StreamError("utf8")
        }
        line += "\n"
        let dir = file.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        if !FileManager.default.fileExists(atPath: file.path) {
            FileManager.default.createFile(atPath: file.path, contents: nil)
        }
        let handle = try FileHandle(forWritingTo: file)
        defer { try? handle.close() }
        try handle.seekToEnd()
        if let d = line.data(using: .utf8) {
            try handle.write(contentsOf: d)
        }
    }

    public static func readMessages(file: URL) throws -> [(role: String, content: String)] {
        let raw = try String(contentsOf: file, encoding: .utf8)
        var messages: [(String, String)] = []
        for line in raw.split(whereSeparator: \.isNewline) {
            let trimmed = line.trimmingCharacters(in: .whitespaces)
            guard !trimmed.isEmpty,
                  let data = trimmed.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let type = obj["type"] as? String,
                  type == "message"
            else { continue }
            let role = obj["role"] as? String ?? "user"
            let content = obj["content"] as? String ?? ""
            messages.append((role, content))
        }
        return messages
    }
}
