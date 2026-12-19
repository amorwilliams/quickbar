import XCTest
@testable import QuickbarKit

final class SettingsSemanticSubtitleTests: XCTestCase {
    func testShortOneLiner() {
        XCTAssertEqual(
            SettingsLogic.semanticRerankSubtitle(
                provider: "ollama",
                resolvedModel: "qwen3-embedding:0.6b",
                keepAlive: "30m"
            ),
            "Ollama · qwen3-embedding:0.6b · keep_alive 30m"
        )
    }

    func testMissingPartsAreSkipped() {
        XCTAssertEqual(
            SettingsLogic.semanticRerankSubtitle(provider: "splash", resolvedModel: "", keepAlive: ""),
            "Splash"
        )
        XCTAssertEqual(
            SettingsLogic.semanticRerankSubtitle(provider: "", resolvedModel: "m", keepAlive: "5m"),
            "— · m · keep_alive 5m"
        )
    }
}
