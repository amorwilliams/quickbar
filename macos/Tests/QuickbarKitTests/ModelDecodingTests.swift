import XCTest
@testable import QuickbarKit

final class ModelDecodingTests: XCTestCase {
    func testToolViewSnakeCase() throws {
        let data = try fixture("tool_view")
        let tool = try JSONDecoder().decode(ToolView.self, from: data)
        XCTAssertEqual(tool.id, "splash")
        XCTAssertEqual(tool.toolType, "splash")
        XCTAssertEqual(tool.iconUrl?.hasPrefix("data:"), true)
        XCTAssertEqual(tool.actions.count, 2)
        XCTAssertEqual(tool.actions[1].requiresConfirm, true)
        XCTAssertEqual(tool.status.kind, .stopped)
        XCTAssertEqual(tool.models.first?.modelDir, "/tmp/demo")
    }

    func testSearchHitsCamelCase() throws {
        let data = try fixture("search_hits")
        let hits = try JSONDecoder().decode([SearchHit].self, from: data)
        XCTAssertEqual(hits.count, 2)
        XCTAssertEqual(hits[0].toolId, "splash")
        XCTAssertEqual(hits[0].matchKind, .exact)
        XCTAssertEqual(hits[1].modelId, "demo")
    }

    func testThemeAndShortcut() throws {
        let theme = try JSONDecoder().decode(ThemeStatus.self, from: try fixture("theme_status"))
        XCTAssertEqual(theme.preference, .followSystem)
        XCTAssertEqual(theme.preferenceId, "follow_system")

        let shortcut = try JSONDecoder().decode(ShortcutStatus.self, from: try fixture("shortcut_status"))
        XCTAssertEqual(shortcut.enabled, true)
        XCTAssertEqual(shortcut.accelerator, "CommandOrControl+Shift+Space")
        XCTAssertEqual(shortcut.default, "CommandOrControl+Shift+Space")
    }

    func testIgnoresUnknownFields() throws {
        let raw = """
        {"service":"quickbar","version":"0.5.0","protocol":2,"pid":1,"extraFuture":true}
        """.data(using: .utf8)!
        let ping = try JSONDecoder().decode(PingResult.self, from: raw)
        XCTAssertEqual(ping.service, "quickbar")
        XCTAssertEqual(ping.protocolVersion, 2)
    }

    private func fixture(_ name: String) throws -> Data {
        let url = Bundle.module.url(forResource: name, withExtension: "json", subdirectory: "Fixtures")
            ?? Bundle.module.url(forResource: name, withExtension: "json")
        guard let url else {
            throw NSError(domain: "fixture", code: 1, userInfo: [NSLocalizedDescriptionKey: name])
        }
        return try Data(contentsOf: url)
    }
}
