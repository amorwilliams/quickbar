import XCTest
@testable import QuickbarKit

final class ChatErrorMappingTests: XCTestCase {
    func testMapsCouldNotConnectToSplashNotRunning() {
        let p = ChatErrorMapper.map(
            message: "Could not connect to the server.",
            provider: .splash
        )
        XCTAssertEqual(p.kind, .splashNotRunning)
        XCTAssertEqual(p.title, "Splash 未启动")
        XCTAssertTrue(p.actions.contains(.startSplash))
        XCTAssertTrue(p.actions.contains(.retry))
    }

    func testMapsConnectionFailureToOllamaNotRunning() {
        let p = ChatErrorMapper.map(
            message: "Connection refused",
            provider: .ollama
        )
        XCTAssertEqual(p.kind, .ollamaNotRunning)
        XCTAssertEqual(p.title, "Ollama 未启动")
        XCTAssertTrue(p.actions.contains(.startOllama))
    }

    func testMapsURLErrorCannotConnect() {
        let err = URLError(.cannotConnectToHost)
        let p = ChatErrorMapper.map(error: err, provider: .splash, model: "local/qwen")
        XCTAssertEqual(p.kind, .splashNotRunning)
    }

    func testMapsTimeoutAndNetwork() {
        XCTAssertEqual(
            ChatErrorMapper.map(message: "Request timed out", provider: .splash).kind,
            .timeout
        )
        XCTAssertEqual(
            ChatErrorMapper.map(error: URLError(.timedOut), provider: .ollama).kind,
            .timeout
        )
        XCTAssertEqual(
            ChatErrorMapper.map(message: "network offline", provider: .splash).kind,
            .network
        )
    }

    func testMapsModelUnavailable() {
        let p = ChatErrorMapper.map(
            message: "模型 id 无效（local/default）：请从已发现的 Splash/Ollama 模型中选择",
            provider: .splash,
            model: "local/default"
        )
        XCTAssertEqual(p.kind, .modelUnavailable)
        XCTAssertEqual(p.title, "模型不可用")
        XCTAssertTrue(p.actions.contains(.switchModel))
        XCTAssertFalse(p.actions.contains(.startSplash))
    }

    func testUsableModelsFiltersPlaceholders() {
        let filtered = ChatErrorMapper.usableModels([
            "local/default",
            "local/qwen4-35b",
            "ollama/qwen4:35b",
            "llama3.2",
            "",
            "default",
        ])
        XCTAssertEqual(filtered, ["local/qwen4-35b", "ollama/qwen4:35b"])
    }

    func testHeaderStatusReflectsRuntimeAndModelCount() {
        XCTAssertEqual(
            ChatErrorMapper.headerStatus(
                provider: .splash,
                splashRunning: false,
                ollamaRunning: true,
                modelCount: 0
            ),
            "Splash 未运行 · 无可用模型"
        )
        XCTAssertEqual(
            ChatErrorMapper.headerStatus(
                provider: .ollama,
                splashRunning: true,
                ollamaRunning: true,
                modelCount: 3
            ),
            "Ollama 运行中 · 3 模型"
        )
        XCTAssertEqual(
            ChatErrorMapper.headerStatus(
                provider: .pi,
                splashRunning: nil,
                ollamaRunning: nil,
                modelCount: 2
            ),
            "Pi · 2 模型"
        )
    }

    func testMapsPiMissingAndKeyErrors() {
        let missing = ChatErrorMapper.map(
            message: "未找到 pi（请安装 pi 或检查 PATH / nvm）",
            provider: .pi
        )
        XCTAssertEqual(missing.kind, .piMissing)
        let key = ChatErrorMapper.map(
            message: "Pi 模型 bailian/qwen 缺少有效密钥：请在 pi 中配置",
            provider: .pi,
            model: "pi:bailian/qwen"
        )
        XCTAssertEqual(key.kind, .piKeyMissing)
    }

    func testRecoveryActionTitles() {
        XCTAssertEqual(ChatRecoveryAction.startSplash.title, "启动 Splash")
        XCTAssertEqual(ChatRecoveryAction.startOllama.title, "启动 Ollama")
        XCTAssertEqual(ChatRecoveryAction.redetect.title, "重新检测")
        XCTAssertEqual(ChatRecoveryAction.switchModel.title, "切换模型")
        XCTAssertEqual(ChatRecoveryAction.retry.title, "重试")
    }
}
