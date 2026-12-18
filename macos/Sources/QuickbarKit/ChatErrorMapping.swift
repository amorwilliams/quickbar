import Foundation

/// Inline recovery actions shown when chat fails to reach Splash/Ollama.
public enum ChatRecoveryAction: String, Equatable, CaseIterable, Sendable {
    case startSplash
    case startOllama
    case redetect
    case switchModel
    case retry

    public var title: String {
        switch self {
        case .startSplash: return "启动 Splash"
        case .startOllama: return "启动 Ollama"
        case .redetect: return "重新检测"
        case .switchModel: return "切换模型"
        case .retry: return "重试"
        }
    }
}

/// Classified chat failure with a Chinese, actionable message.
public enum ChatErrorKind: Equatable, Sendable {
    case splashNotRunning
    case ollamaNotRunning
    case modelUnavailable
    case timeout
    case network
    case unknown(String)

    public var message: String {
        switch self {
        case .splashNotRunning:
            return "Splash 未启动"
        case .ollamaNotRunning:
            return "Ollama 未启动"
        case .modelUnavailable:
            return "模型不可用"
        case .timeout:
            return "请求超时，请检查本地模型服务后重试"
        case .network:
            return "网络错误，请检查本机 Splash/Ollama 连接"
        case .unknown(let raw):
            let trimmed = raw.trimmingCharacters(in: .whitespacesAndNewlines)
            return trimmed.isEmpty ? "聊天失败" : trimmed
        }
    }

    /// Suggested inline buttons for this failure.
    public var actions: [ChatRecoveryAction] {
        switch self {
        case .splashNotRunning:
            return [.startSplash, .redetect, .switchModel, .retry]
        case .ollamaNotRunning:
            return [.startOllama, .redetect, .switchModel, .retry]
        case .modelUnavailable:
            return [.switchModel, .redetect, .retry]
        case .timeout, .network:
            return [.redetect, .startSplash, .startOllama, .retry]
        case .unknown:
            return [.redetect, .retry, .switchModel]
        }
    }
}

public struct ChatErrorPresentation: Equatable, Sendable {
    public let kind: ChatErrorKind
    public let detail: String?
    public let provider: String
    public let model: String

    public init(kind: ChatErrorKind, detail: String? = nil, provider: String, model: String) {
        self.kind = kind
        self.detail = detail
        self.provider = provider
        self.model = model
    }

    public var title: String { kind.message }

    /// Multiline copy shown inside the transcript / error banner.
    public var displayText: String {
        var lines = [kind.message]
        if let detail, !detail.isEmpty, detail != kind.message {
            lines.append(detail)
        }
        return lines.joined(separator: "\n")
    }

    public var actions: [ChatRecoveryAction] { kind.actions }
}

/// Pure helpers for mapping failures and filtering picker models.
public enum ChatErrorMapper {
    public static func map(
        error: Error,
        provider: ChatClient.Provider,
        model: String = ""
    ) -> ChatErrorPresentation {
        let raw = (error as? LocalizedError)?.errorDescription
            ?? error.localizedDescription
        let kind = classify(message: raw, provider: provider, model: model, urlError: error as? URLError)
        let detail: String?
        switch kind {
        case .splashNotRunning, .ollamaNotRunning, .modelUnavailable, .timeout, .network:
            detail = nextStepHint(for: kind, provider: provider, model: model)
        case .unknown:
            detail = sanitizeEnglishNoise(raw)
        }
        return ChatErrorPresentation(
            kind: kind,
            detail: detail,
            provider: provider.rawValue,
            model: model
        )
    }

    public static func map(
        message: String,
        provider: ChatClient.Provider,
        model: String = ""
    ) -> ChatErrorPresentation {
        let kind = classify(message: message, provider: provider, model: model, urlError: nil)
        return ChatErrorPresentation(
            kind: kind,
            detail: nextStepHint(for: kind, provider: provider, model: model),
            provider: provider.rawValue,
            model: model
        )
    }

    public static func classify(
        message: String,
        provider: ChatClient.Provider,
        model: String = "",
        urlError: URLError? = nil
    ) -> ChatErrorKind {
        let lower = message.lowercased()

        if let urlError {
            switch urlError.code {
            case .timedOut:
                return .timeout
            case .cannotConnectToHost, .cannotFindHost, .networkConnectionLost,
                 .notConnectedToInternet, .dnsLookupFailed:
                return provider == .ollama ? .ollamaNotRunning : .splashNotRunning
            default:
                break
            }
        }

        if looksLikeTimeout(lower) {
            return .timeout
        }
        if looksLikeModelMissing(lower, model: model) {
            return .modelUnavailable
        }
        if looksLikeConnectionFailure(lower) {
            return provider == .ollama ? .ollamaNotRunning : .splashNotRunning
        }
        if lower.contains("splash") && (lower.contains("未启动") || lower.contains("not running") || lower.contains("启动")) {
            return .splashNotRunning
        }
        if lower.contains("ollama") && (lower.contains("未启动") || lower.contains("not running") || lower.contains("启动")) {
            return .ollamaNotRunning
        }
        if looksLikeNetwork(lower) {
            return .network
        }
        return .unknown(sanitizeEnglishNoise(message) ?? message)
    }

    public static func nextStepHint(
        for kind: ChatErrorKind,
        provider: ChatClient.Provider,
        model: String
    ) -> String? {
        switch kind {
        case .splashNotRunning:
            return "可点「启动 Splash」，就绪后点「重试」。"
        case .ollamaNotRunning:
            return "可点「启动 Ollama」；若未安装请先安装 Ollama 应用。"
        case .modelUnavailable:
            if model.isEmpty {
                return "请点「切换模型」选择已发现的本地模型，或「重新检测」。"
            }
            return "当前模型 \(model) 不可用，请切换到已发现的模型。"
        case .timeout:
            return "\(provider.rawValue) 响应过慢，确认服务已启动后重试。"
        case .network:
            return "请确认本机 \(provider.rawValue) 端口可访问后点「重新检测」。"
        case .unknown:
            return nil
        }
    }

    /// Drop placeholder / empty ids from the model picker.
    public static func usableModels(_ ids: [String]) -> [String] {
        ids.filter { id in
            let trimmed = id.trimmingCharacters(in: .whitespacesAndNewlines)
            return !trimmed.isEmpty && !ChatClient.isPlaceholderModel(trimmed)
        }
    }

    /// Compact header status next to the model picker.
    public static func headerStatus(
        provider: ChatClient.Provider,
        splashRunning: Bool?,
        ollamaRunning: Bool?,
        modelCount: Int
    ) -> String {
        let running: Bool?
        let name: String
        switch provider {
        case .splash:
            running = splashRunning
            name = "Splash"
        case .ollama:
            running = ollamaRunning
            name = "Ollama"
        }
        let state: String
        switch running {
        case true: state = "\(name) 运行中"
        case false: state = "\(name) 未运行"
        case nil: state = name
        }
        if modelCount > 0 {
            return "\(state) · \(modelCount) 模型"
        }
        return "\(state) · 无可用模型"
    }

    // MARK: - Private

    private static func looksLikeTimeout(_ lower: String) -> Bool {
        lower.contains("timed out")
            || lower.contains("timeout")
            || lower.contains("超时")
    }

    private static func looksLikeConnectionFailure(_ lower: String) -> Bool {
        lower.contains("could not connect to the server")
            || lower.contains("couldn’t connect to the server")
            || lower.contains("couldn't connect to the server")
            || lower.contains("connection refused")
            || lower.contains("failed to connect")
            || lower.contains("无法连接")
            || lower.contains("不能连接")
            || lower.contains("连接被拒绝")
            || lower.contains("未启动")
            || (lower.contains("请确认") && lower.contains("已启动"))
    }

    private static func looksLikeModelMissing(_ lower: String, model: String) -> Bool {
        if lower.contains("模型不可用")
            || lower.contains("模型 id 无效")
            || lower.contains("model not found")
            || lower.contains("unknown model")
            || lower.contains("no such model")
            || lower.contains("无可用模型")
            || lower.contains("未发现本地聊天模型")
        {
            return true
        }
        if !model.isEmpty, lower.contains(model.lowercased()), lower.contains("http 404") {
            return true
        }
        if lower.contains("http 404") { return true }
        return false
    }

    private static func looksLikeNetwork(_ lower: String) -> Bool {
        lower.contains("network")
            || lower.contains("offline")
            || lower.contains("网络")
            || lower.contains("dns")
    }

    private static func sanitizeEnglishNoise(_ message: String) -> String? {
        let trimmed = message.trimmingCharacters(in: .whitespacesAndNewlines)
        let lower = trimmed.lowercased()
        if lower == "could not connect to the server."
            || lower == "couldn’t connect to the server."
            || lower == "couldn't connect to the server."
        {
            return nil
        }
        return trimmed.isEmpty ? nil : trimmed
    }
}
