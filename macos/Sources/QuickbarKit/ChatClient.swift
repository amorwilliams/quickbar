import Foundation

/// OpenAI-compatible streaming chat against Splash / Ollama.
public final class ChatClient: @unchecked Sendable {
    public enum Provider: String, CaseIterable, Sendable {
        case splash
        case ollama

        public var baseURL: URL {
            switch self {
            case .splash: return URL(string: "http://127.0.0.1:11435/v1")!
            case .ollama: return URL(string: "http://127.0.0.1:11434/v1")!
            }
        }

        public var locality: String { "本地" }
    }

    public struct StreamError: Error, LocalizedError {
        public let message: String
        public var errorDescription: String? { message }
        public init(_ message: String) { self.message = message }
    }

    private var sessionTask: Task<Void, Never>?
    private let session: URLSession

    public init(session: URLSession = .shared) {
        self.session = session
    }

    public func cancel() {
        sessionTask?.cancel()
        sessionTask = nil
    }

    /// Legacy placeholders that must never be POSTed as `model`.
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

    /// Pick a chat model from discovered ids. Placeholders resolve to the best chat model.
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

    public static func resolve(model: String) -> (Provider, String) {
        let m = model.trimmingCharacters(in: .whitespacesAndNewlines)
        if m.hasPrefix("ollama/") {
            return (.ollama, String(m.dropFirst("ollama/".count)))
        }
        if m.hasPrefix("ollama:") {
            return (.ollama, String(m.dropFirst("ollama:".count)))
        }
        if m.hasPrefix("splash/") {
            return (.splash, String(m.dropFirst("splash/".count)))
        }
        if m.hasPrefix("local/") {
            return (.splash, m)
        }
        if m.isEmpty || isPlaceholderModel(m) {
            return (.splash, m)
        }
        return (.splash, m)
    }

    public func listModels(provider: Provider, timeout: TimeInterval = 2) async throws -> [String] {
        let url = provider.baseURL.appendingPathComponent("models")
        var request = URLRequest(url: url)
        request.timeoutInterval = timeout
        let (data, response) = try await session.data(for: request)
        if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw StreamError("HTTP \(http.statusCode) listing \(provider.rawValue) models")
        }
        return Self.parseOpenAIModelIds(from: data)
    }

    /// Discover picker labels: Splash ids first, then `ollama/<id>`.
    public func discoverChatModelLabels() async -> [String] {
        var out: [String] = []
        if let splash = try? await listModels(provider: .splash) {
            for id in splash where !Self.isEmbeddingModel(id) {
                out.append(id)
            }
        }
        if let ollama = try? await listModels(provider: .ollama) {
            for id in ollama where !Self.isEmbeddingModel(id) {
                let label = id.hasPrefix("ollama/") ? id : "ollama/\(id)"
                if !out.contains(label) {
                    out.append(label)
                }
            }
        }
        return out
    }

    public func stream(
        provider: Provider,
        model: String,
        messages: [(role: String, content: String)],
        onDelta: @escaping @Sendable (String) -> Void
    ) async throws -> String {
        cancel()
        if Self.isPlaceholderModel(model) {
            throw StreamError("模型 id 无效（\(model)）：请从已发现的 Splash/Ollama 模型中选择")
        }
        let url = provider.baseURL.appendingPathComponent("chat/completions")
        var request = URLRequest(url: url)
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.timeoutInterval = 180
        let body: [String: Any] = [
            "model": model,
            "stream": true,
            "messages": messages.map { ["role": $0.role, "content": $0.content] },
        ]
        request.httpBody = try JSONSerialization.data(withJSONObject: body)

        do {
            let (bytes, response) = try await session.bytes(for: request)
            if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                if http.statusCode == 404 {
                    throw StreamError("模型不可用：\(model)")
                }
                throw StreamError("HTTP \(http.statusCode)：请确认 \(provider.rawValue) 已启动且模型 \(model) 可用")
            }
            var full = ""
            for try await line in bytes.lines {
                try Task.checkCancellation()
                let raw = line.trimmingCharacters(in: .whitespaces)
                guard raw.hasPrefix("data:") else { continue }
                let payload = raw.dropFirst(5).trimmingCharacters(in: .whitespaces)
                if payload == "[DONE]" { break }
                guard let pdata = payload.data(using: .utf8),
                      let obj = try? JSONSerialization.jsonObject(with: pdata) as? [String: Any],
                      let choices = obj["choices"] as? [[String: Any]],
                      let delta = choices.first?["delta"] as? [String: Any],
                      let piece = delta["content"] as? String
                else { continue }
                full += piece
                onDelta(piece)
            }
            if full.isEmpty {
                throw StreamError("模型无输出：请确认 Splash/Ollama 已启动并选择可用模型")
            }
            return full
        } catch let stream as StreamError {
            throw stream
        } catch let url as URLError {
            throw url
        } catch {
            throw StreamError(error.localizedDescription)
        }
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
