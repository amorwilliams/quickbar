import XCTest
@testable import QuickbarKit

final class DefaultLlmModelTests: XCTestCase {
    func testDecodeDefaultLlmModelView() throws {
        let json = """
        {
          "configured": "ollama/qwen4:35b-a3b",
          "effective": "ollama/qwen4:35b-a3b",
          "models": [
            {"id":"","label":"自动（发现可用模型）","kind":"auto","available":true},
            {"id":"local/qwen4-35b-a3b","label":"local/qwen4-35b-a3b","kind":"splash","available":true,"detail":"Splash · 本地"},
            {"id":"ollama/qwen4:35b-a3b","label":"ollama/qwen4:35b-a3b","kind":"ollama","available":true}
          ]
        }
        """
        let view = try JSONDecoder().decode(DefaultLlmModelView.self, from: Data(json.utf8))
        XCTAssertEqual(view.configured, "ollama/qwen4:35b-a3b")
        XCTAssertEqual(view.effective, "ollama/qwen4:35b-a3b")
        XCTAssertEqual(view.models.count, 3)
        XCTAssertEqual(view.models[0].id, "")
        XCTAssertEqual(view.models[1].kind, "splash")
    }

    func testPickPrefersConfiguredOverBestScore() {
        let ids = ["local/qwen4-35b-a3b", "local/qwen3.8-27b-q8"]
        XCTAssertEqual(
            ChatClient.pickChatModel(from: ids, preferred: "local/qwen3.8-27b-q8"),
            "local/qwen3.8-27b-q8"
        )
        XCTAssertNil(ChatClient.pickChatModel(from: ids, preferred: "local/missing"))
        XCTAssertEqual(
            ChatClient.pickChatModel(from: ids, preferred: "local/default"),
            "local/qwen4-35b-a3b"
        )
    }
}
