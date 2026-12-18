import XCTest
@testable import QuickbarKit

final class EngineSettingsLogicTests: XCTestCase {
    func testSidebarOrder() {
        let order = SettingsTabId.sidebarOrder.map(\.rawValue)
        XCTAssertEqual(order, [
            "general", "agents", "engines", "shortcuts", "tools", "deps", "maintain",
        ])
        XCTAssertEqual(SettingsTabId.engines.label, "模型引擎")
        XCTAssertEqual(SettingsTabId.agents.label, "智能体")
        XCTAssertFalse(SettingsTabId.allCases.map(\.rawValue).contains("splash"))
    }

    func testRunStateLabels() {
        XCTAssertEqual(SettingsLogic.runStateLabel("running"), "运行中")
        XCTAssertEqual(SettingsLogic.runStateLabel("stopped"), "已停止")
        XCTAssertEqual(SettingsLogic.runStateLabel("starting"), "启动中")
    }

    func testInstalledAndAddableEngines() {
        let engines = [
            EngineProviderView(id: "splash", name: "Splash", installed: true, placeholder: false),
            EngineProviderView(id: "ollama", name: "Ollama", installed: true, placeholder: false),
            EngineProviderView(id: "mlx", name: "MLX", detail: "可添加", placeholder: true),
        ]
        XCTAssertEqual(SettingsLogic.installedEngines(from: engines).map(\.id), ["splash", "ollama"])
        XCTAssertEqual(SettingsLogic.addableEngines(from: engines).map(\.id), ["mlx"])
    }

    func testAddableEnginesFallsBackToCatalog() {
        let wired = [
            EngineProviderView(id: "splash", name: "Splash", installed: true, placeholder: false),
        ]
        let catalog = SettingsLogic.builtinAddableEngineCatalog
        let addable = SettingsLogic.addableEngines(from: wired, catalog: catalog)
        XCTAssertFalse(addable.isEmpty)
        XCTAssertTrue(addable.allSatisfy(\.placeholder))
        XCTAssertTrue(addable.contains(where: { $0.id == "llama_cpp" }))
    }

    func testEngineFormIpcParams() {
        var form = EngineProviderFormState(
            command: "ollama",
            port: 11434,
            baseUrl: "http://127.0.0.1:11434",
            modelsRoot: "",
            draftRoot: "",
            extraArgs: "--verbose",
            envText: "FOO=1",
            autoStart: true,
            preferredModel: "qwen3-embedding:0.6b"
        )
        switch form.ipcParams() {
        case .success(let params):
            XCTAssertEqual(params["command"] as? String, "ollama")
            XCTAssertEqual(params["port"] as? Int, 11434)
            XCTAssertEqual(params["autoStart"] as? Bool, true)
            XCTAssertEqual(params["extraArgs"] as? [String], ["--verbose"])
            XCTAssertEqual(params["preferredModel"] as? String, "qwen3-embedding:0.6b")
        case .failure(let err):
            XCTFail(err.message)
        }

        form.envText = "KEY=sk-abcdefghijklmnopqrst"
        if case .success = form.ipcParams() {
            XCTFail("expected secret rejection")
        }

        switch form.ipcParams(clearModelsRoot: true) {
        case .success(let params):
            XCTAssertEqual(params["clearModelsRoot"] as? Bool, true)
        case .failure:
            // env still invalid from secret above
            break
        }

        form.envText = "FOO=1"
        switch form.ipcParams(clearModelsRoot: true, clearDraftRoot: true) {
        case .success(let params):
            XCTAssertEqual(params["clearModelsRoot"] as? Bool, true)
            XCTAssertEqual(params["clearDraftRoot"] as? Bool, true)
        case .failure(let err):
            XCTFail(err.message)
        }
    }

    func testEngineConfigDraftFromStatus() throws {
        let json = """
        {
          "engines": [
            {
              "id": "splash",
              "name": "Splash",
              "installed": true,
              "available": true,
              "enabled": true,
              "autoStart": false,
              "runState": "stopped",
              "detectStatus": "available",
              "port": 11435,
              "placeholder": false
            }
          ],
          "detectedCount": 1,
          "catalog": [],
          "providersConfig": {
            "splash": {
              "command": "splash",
              "port": 11435,
              "modelsRoot": "/tmp/models",
              "draftRoot": "/tmp/draft",
              "autoStart": true
            }
          },
          "models": {},
          "embeddingModel": "",
          "semanticRerank": true,
          "refreshing": false
        }
        """.data(using: .utf8)!
        let status = try JSONDecoder().decode(EnginesStatusView.self, from: json)
        let draft = SettingsLogic.engineConfigDraft(
            engineId: "splash",
            from: status,
            engine: status.engines.first
        )
        XCTAssertEqual(draft.command, "splash")
        XCTAssertEqual(draft.port, 11435)
        XCTAssertEqual(draft.modelsRoot, "/tmp/models")
        XCTAssertEqual(draft.draftRoot, "/tmp/draft")
        XCTAssertTrue(draft.autoStart)
    }

    func testScrollGutterStable() {
        XCTAssertEqual(SettingsLogic.scrollGutterWidth, 14)
        XCTAssertEqual(SettingsLogic.formLabelWidth, 80)
    }

    func testExpandCollapseAnimationConstants() {
        XCTAssertGreaterThanOrEqual(SettingsLogic.expandCollapseDuration, 0.18)
        XCTAssertLessThanOrEqual(SettingsLogic.expandCollapseDuration, 0.22)
        XCTAssertEqual(SettingsLogic.chevronRotationDegrees(expanded: false), 0)
        XCTAssertEqual(SettingsLogic.chevronRotationDegrees(expanded: true), 180)
    }
}
