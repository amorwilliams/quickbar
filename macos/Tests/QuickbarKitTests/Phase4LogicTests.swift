import XCTest
@testable import QuickbarKit

final class Phase4LogicTests: XCTestCase {
    func testOpacityClamp() {
        XCTAssertEqual(SettingsLogic.clampOpacity(10), 55)
        XCTAssertEqual(SettingsLogic.clampOpacity(200), 100)
        XCTAssertEqual(SettingsLogic.clampOpacity(80), 80)
    }

    func testWindowGeometryClamp() {
        let g = WindowGeometryStore.clamp(
            WindowGeometry(x: -100, y: 5000, width: 2000, height: 50),
            monX: 0,
            monY: 0,
            monW: 1440,
            monH: 900
        )
        XCTAssertGreaterThanOrEqual(g.x, 0)
        XCTAssertGreaterThanOrEqual(g.y, 0)
        XCTAssertLessThanOrEqual(g.width, 1440)
        XCTAssertGreaterThanOrEqual(g.height, WindowGeometryStore.minHeight)
        XCTAssertLessThanOrEqual(g.x + g.width, 1440.01)
    }

    func testWindowStateRoundtrip() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("qb-win-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let url = dir.appendingPathComponent("window_state.json")
        let geo = WindowGeometry(x: 12, y: 34, width: 900, height: 700)
        try WindowGeometryStore.saveSettings(geo, to: url)
        let loaded = WindowGeometryStore.load(from: url).settings
        XCTAssertEqual(loaded, geo)
    }

    func testToolMetadataParams() {
        let params = SettingsLogic.updateToolMetadataParams(
            id: "weather",
            name: "天气",
            group: "工具",
            icon: "☀️",
            description: "查天气",
            keywordsCSV: "weather, 天气",
            aliasesCSV: "tq"
        )
        XCTAssertEqual(params["id"] as? String, "weather")
        XCTAssertEqual(params["name"] as? String, "天气")
        XCTAssertEqual(params["group"] as? String, "工具")
        XCTAssertEqual(params["keywords"] as? [String], ["weather", "天气"])
        XCTAssertEqual(params["aliases"] as? [String], ["tq"])
        XCTAssertEqual(SettingsLogic.uninstallParams(id: "weather")["force"] as? Bool, true)
        XCTAssertTrue(SettingsLogic.toolEditable(source: "home", editableFlag: false))
        XCTAssertFalse(SettingsLogic.toolEditable(source: "builtin", editableFlag: false))
    }

    func testWizardStepMapping() {
        XCTAssertEqual(WizardStepId.ordered.count, 7)
        XCTAssertEqual(SettingsLogic.wizardStepIndex(for: .models), 4)
        XCTAssertEqual(SettingsLogic.clampWizardStep(-1), 0)
        XCTAssertEqual(SettingsLogic.clampWizardStep(99), 6)
        XCTAssertTrue(WizardStepId.pi.optional)
        XCTAssertFalse(WizardStepId.detect.optional)
    }

    func testPullProgressParse() {
        let payload = AnyCodable([
            "phase": "progress",
            "model": "bge-m3",
            "line": "pulling manifest",
            "ok": NSNull(),
        ] as [String: Any])
        let parsed = SettingsLogic.parsePullProgress(payload)
        XCTAssertEqual(parsed.phase, .progress)
        XCTAssertEqual(parsed.model, "bge-m3")
        XCTAssertEqual(parsed.line, "pulling manifest")
        XCTAssertEqual(parsed.progress.status, "pulling manifest")
        XCTAssertFalse(parsed.progress.determinate)
    }

    func testPullProgressParseReadsErrorField() {
        let payload = AnyCodable([
            "phase": "error",
            "model": "bge-m3",
            "error": "ollama pull 失败",
        ] as [String: Any])
        let parsed = SettingsLogic.parsePullProgress(payload)
        XCTAssertEqual(parsed.phase, .error)
        XCTAssertEqual(parsed.line, "ollama pull 失败")
    }

    func testPullProgressParseStructuredFields() {
        let payload = AnyCodable([
            "phase": "progress",
            "model": "bge-m3",
            "line": "pulling 8a90fd7d... 45%",
            "status": "pulling 8a90fd7d",
            "percent": 45.0,
            "total": 999_000_000,
            "completed": 450_000_000,
        ] as [String: Any])
        let parsed = SettingsLogic.parsePullProgress(payload)
        XCTAssertTrue(parsed.progress.determinate)
        XCTAssertEqual(parsed.progress.percent, 45.0)
        XCTAssertEqual(parsed.progress.total, 999_000_000)
        XCTAssertEqual(parsed.progress.completed, 450_000_000)
        XCTAssertTrue(parsed.progress.statusLabel.contains("45%"))
    }

    func testParseOllamaPullLinePercentAndJSON() {
        let cli = SettingsLogic.parseOllamaPullLine(
            "pulling 8a90fd7d... 45% ▕█████▏ 450 MB/999 MB 50 MB/s 11s"
        )
        XCTAssertEqual(cli.percent, 45.0)
        XCTAssertEqual(cli.completed, 450_000_000)
        XCTAssertEqual(cli.total, 999_000_000)
        XCTAssertTrue(cli.status.contains("pulling"))

        let json = SettingsLogic.parseOllamaPullLine(
            #"{"status":"downloading","total":1000,"completed":250}"#
        )
        XCTAssertEqual(json.status, "downloading")
        XCTAssertEqual(json.total, 1000)
        XCTAssertEqual(json.completed, 250)
        XCTAssertEqual(json.percent, 25.0)
    }

    func testAppendPullLogCapsLinesAndBytes() {
        var log = ""
        let many = (0..<200).map { "line-\($0)-\(String(repeating: "x", count: 80))" }
        log = SettingsLogic.appendPullLog(log, lines: many, maxLines: 50, maxBytes: 8_000)
        let lines = log.split(separator: "\n")
        XCTAssertLessThanOrEqual(lines.count, 50)
        XCTAssertLessThanOrEqual(log.utf8.count, 8_000)
        XCTAssertTrue(log.contains("line-199"))
        XCTAssertFalse(log.contains("line-0-"))
    }

    func testTruncateAndDisplayPullLog() {
        let long = String(repeating: "a", count: 400)
        XCTAssertTrue(SettingsLogic.truncatePullLine(long, maxChars: 40).hasSuffix("…"))
        XCTAssertEqual(SettingsLogic.truncatePullLine(long, maxChars: 40).count, 41)
        let blob = (0..<100).map { "row\($0)" }.joined(separator: "\n")
        let shown = SettingsLogic.displayPullLog(blob, maxLines: 10, maxLineChars: 20)
        XCTAssertEqual(shown.split(separator: "\n").count, 10)
        XCTAssertTrue(shown.contains("row99"))
        XCTAssertTrue(shown.hasPrefix("row90"))
        XCTAssertFalse(shown.split(separator: "\n").contains("row0"))
    }

    /// Repro: flooding append without caps would grow without bound (pre-fix freeze path).
    func testPullLogFloodStaysBounded() {
        let flood = (0..<5_000).map { "Downloading \($0)% \(String(repeating: "#", count: 120))" }
        let capped = SettingsLogic.appendPullLog("", lines: flood)
        XCTAssertLessThanOrEqual(capped.split(separator: "\n").count, SettingsLogic.pullLogMaxLines)
        XCTAssertLessThanOrEqual(capped.utf8.count, SettingsLogic.pullLogMaxBytes)
        let display = SettingsLogic.displayPullLog(capped)
        XCTAssertLessThan(display.utf8.count, capped.utf8.count + 1)
        XCTAssertLessThanOrEqual(display.split(separator: "\n").count, 40)
    }

    func testThemeAndSourceLabels() {
        XCTAssertEqual(SettingsLogic.themePreference(from: "dark"), .dark)
        XCTAssertEqual(SettingsLogic.themePreference(from: "nope"), .followSystem)
        XCTAssertEqual(SettingsLogic.sourceLabel("prefs"), "来源：用户设置")
        let probe = SettingsLogic.formatProbe(
            BinaryProbe(found: true, path: "/opt/homebrew/bin/splash", version: "1.0"),
            missing: "未安装"
        )
        XCTAssertTrue(probe.ok)
        XCTAssertTrue(probe.text.contains("splash"))
    }

    func testSemanticAndWizardDecoding() throws {
        let semanticJSON = """
        {
          "enabled": true,
          "embeddingModel": "bge-m3",
          "resolvedModel": "bge-m3",
          "provider": "ollama",
          "availableModels": ["bge-m3"],
          "recommendedModels": [{"id":"bge-m3","label":"BGE","sizeHint":"1.2GB"}],
          "keepAlive": "30m",
          "ollamaRunning": true,
          "ollamaBinaryFound": true,
          "ollamaAutoStarted": false
        }
        """.data(using: .utf8)!
        let sem = try JSONDecoder().decode(SemanticSettingsView.self, from: semanticJSON)
        XCTAssertEqual(sem.provider, "ollama")
        XCTAssertEqual(sem.recommendedModels.first?.id, "bge-m3")

        let wizardJSON = """
        {
          "wizardCompleted": false,
          "shouldAutoOpen": true,
          "deps": {
            "splash": {"found": false},
            "brew": {"found": true, "path": "/opt/homebrew/bin/brew"},
            "node": {"found": false},
            "deno": {"found": false},
            "brewInstallUrl": "https://brew.sh",
            "brewInstallCmd": "brew",
            "splashInstallCmd": "brew install splash",
            "nodeInstallCmd": "brew install node",
            "denoInstallCmd": "brew install deno",
            "platform": {
              "os": "macos",
              "arch": "aarch64",
              "splashBrewSupported": true
            }
          },
          "modelsCount": 0,
          "modelNames": [],
          "pi": {
            "pi": {"found": false},
            "configDir": "/tmp",
            "configDirSource": "default",
            "modelsPath": "/tmp/models.json",
            "modelsExists": false,
            "splashConfigured": false,
            "splashModelCount": 0,
            "splashModelIds": []
          }
        }
        """.data(using: .utf8)!
        let wiz = try JSONDecoder().decode(WizardStatus.self, from: wizardJSON)
        XCTAssertTrue(SettingsLogic.shouldAutoOpenWizard(wiz))
        XCTAssertFalse(wiz.deps.splash.found)
    }
}
