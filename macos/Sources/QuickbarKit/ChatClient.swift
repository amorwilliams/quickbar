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

        public var defaultModel: String {
            switch self {
            case .splash: return "local/default"
            case .ollama: return "llama3.2"
            }
        }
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

    public static func resolve(model: String) -> (Provider, String) {
        let m = model.trimmingCharacters(in: .whitespacesAndNewlines)
        if m.hasPrefix("ollama/") || m.hasPrefix("ollama:") {
            let id = m.split(whereSeparator: { $0 == "/" || $0 == ":" }).dropFirst().joined(separator: "/")
            return (.ollama, id.isEmpty ? Provider.ollama.defaultModel : id)
        }
        if m.hasPrefix("splash/") || m.hasPrefix("local/") {
            return (.splash, m)
        }
        return (.splash, m.isEmpty ? Provider.splash.defaultModel : m)
    }

    public func stream(
        provider: Provider,
        model: String,
        messages: [(role: String, content: String)],
        onDelta: @escaping @Sendable (String) -> Void
    ) async throws -> String {
        cancel()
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

        let (bytes, response) = try await session.bytes(for: request)
        if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
            throw StreamError("HTTP \(http.statusCode)：请确认 \(provider.rawValue) 已启动")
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
