import XCTest
@testable import QuickbarKit

final class AgentSettingsLogicTests: XCTestCase {
    func testDetectStatusLabels() {
        XCTAssertEqual(SettingsLogic.detectStatusLabel("available"), "可用")
        XCTAssertEqual(SettingsLogic.detectStatusLabel("not_installed"), "未安装")
        XCTAssertEqual(SettingsLogic.detectStatusLabel("needs_login"), "需登录")
        XCTAssertEqual(SettingsLogic.detectStatusLabel("version_low"), "版本过低")
        XCTAssertEqual(SettingsLogic.detectStatusLabel("disabled"), "已禁用")
    }

    func testEnvRoundtripAndRejectSecrets() {
        let text = "FOO=bar\n$API_KEY\n"
        switch SettingsLogic.parseEnvText(text) {
        case .success(let map):
            XCTAssertEqual(map["FOO"], "bar")
            XCTAssertEqual(map["API_KEY"], "$API_KEY")
            let rendered = SettingsLogic.envMapToText(map)
            XCTAssertTrue(rendered.contains("FOO=bar"))
            XCTAssertTrue(rendered.contains("$API_KEY"))
        case .failure(let err):
            XCTFail(err.message)
        }

        switch SettingsLogic.parseEnvText("KEY=sk-abcdefghijklmnopqrst") {
        case .success:
            XCTFail("should reject inline secrets")
        case .failure(let err):
            XCTAssertTrue(err.message.contains("密钥") || err.message.contains("$"))
        }
    }

    func testExtraArgsParse() {
        XCTAssertEqual(SettingsLogic.parseExtraArgs("  --foo  bar "), ["--foo", "bar"])
        XCTAssertEqual(SettingsLogic.extraArgsToText(["--foo", "bar"]), "--foo bar")
    }

    func testModuleModelOptionsFilterByProvider() {
        let models = [
            LlmModelOptionStub(id: "", label: "auto", kind: "auto"),
            LlmModelOptionStub(id: "pi:bailian/qwen", label: "qwen", kind: "pi"),
            LlmModelOptionStub(id: "claude:anthropic/sonnet", label: "sonnet", kind: "claude"),
        ].map(\.asOption)
        let filtered = SettingsLogic.moduleModelOptions(models: models, allowedProviders: ["pi"])
        XCTAssertEqual(filtered.map(\.id), ["", "pi:bailian/qwen"])
    }

    func testGlobalFollowLabel() {
        XCTAssertEqual(
            SettingsLogic.globalFollowLabel(agent: "pi", model: "pi:bailian/qwen"),
            "跟随全局（pi · pi:bailian/qwen）"
        )
        XCTAssertTrue(SettingsLogic.globalFollowLabel(agent: "", model: "").contains("自动"))
    }

    func testProviderFormIpcParams() {
        var form = AgentProviderFormState(
            command: "/usr/local/bin/pi",
            defaultModel: "pi:bailian/qwen",
            defaultEffort: "high",
            extraArgs: "--offline",
            envText: "FOO=1",
            timeoutSecs: 90,
            permissions: ""
        )
        switch form.ipcParams() {
        case .success(let params):
            XCTAssertEqual(params["command"] as? String, "/usr/local/bin/pi")
            XCTAssertEqual(params["defaultEffort"] as? String, "high")
            XCTAssertEqual(params["timeoutSecs"] as? Int, 90)
            XCTAssertEqual(params["extraArgs"] as? [String], ["--offline"])
        case .failure(let err):
            XCTFail(err.message)
        }

        form.envText = "KEY=sk-abcdefghijklmnopqrst"
        if case .success = form.ipcParams() {
            XCTFail("expected secret rejection")
        }
    }

    func testDecodeAgentsStatusExtended() throws {
        let json = """
        {
          "agents": [
            {
              "id": "pi",
              "name": "Pi",
              "installed": true,
              "available": true,
              "enabled": true,
              "placeholder": false,
              "detectStatus": "available",
              "badges": ["聊天", "自动化"],
              "configFields": [
                {"kind": "command", "key": "command", "label": "命令", "required": true}
              ]
            },
            {
              "id": "claude",
              "name": "Claude Code",
              "installed": false,
              "available": false,
              "enabled": false,
              "placeholder": true,
              "detectStatus": "not_installed"
            }
          ],
          "defaultAgent": "pi",
          "defaultEffort": "high",
          "detectedCount": 1,
          "modules": {
            "defaultAgent": "pi",
            "defaultModel": "pi:bailian/qwen",
            "defaultEffort": "high",
            "suggest": "follow",
            "chat": "pi:deepseek/flash",
            "automation": "follow",
            "creator": "follow",
            "providersByModule": {"chat": ["pi"], "suggest": ["pi"]}
          },
          "providersConfig": {
            "pi": {"enabled": true, "command": "pi", "timeoutSecs": 120, "extraArgs": [], "env": {}}
          },
          "catalog": [
            {"id": "gemini", "name": "Gemini CLI", "placeholder": true}
          ]
        }
        """
        let view = try JSONDecoder().decode(AgentsStatusView.self, from: Data(json.utf8))
        XCTAssertEqual(view.defaultEffort, "high")
        XCTAssertEqual(view.detectedCount, 1)
        XCTAssertEqual(view.agents.count, 2)
        XCTAssertEqual(view.agents[0].badges, ["聊天", "自动化"])
        XCTAssertEqual(view.agents[0].configFields.first?.key, "command")
        XCTAssertEqual(view.modules?.chat, "pi:deepseek/flash")
        XCTAssertEqual(view.modules?.providersByModule["chat"], ["pi"])
        XCTAssertEqual(view.providersConfig["pi"]?.timeoutSecs, 120)
        XCTAssertEqual(view.catalog.first?.id, "gemini")
        XCTAssertEqual(SettingsLogic.installedAgents(from: view.agents).count, 1)
        XCTAssertEqual(SettingsLogic.addableAgents(from: view.agents).count, 1)
        XCTAssertEqual(
            SettingsLogic.addableAgents(from: view.agents, catalog: view.catalog).count,
            1
        )
    }

    func testAddableAgentsFallsBackToCatalog() {
        let catalog = SettingsLogic.builtinAddableCatalog
        let addable = SettingsLogic.addableAgents(from: [], catalog: catalog)
        XCTAssertEqual(addable.map(\.id), ["claude", "codex", "gemini", "custom"])
        XCTAssertTrue(addable.allSatisfy(\.placeholder))
        XCTAssertEqual(SettingsLogic.detectStatusLabel("placeholder"), "可添加")
    }

    func testTrailingPickerWidths() {
        XCTAssertEqual(SettingsLogic.trailingPickerWidth, 280)
        XCTAssertEqual(SettingsLogic.trailingPickerNarrowWidth, 160)
    }

    func testAgentFormLayoutConstants() {
        XCTAssertEqual(SettingsLogic.formLabelWidth, 80)
        XCTAssertEqual(SettingsLogic.formTimeoutFieldWidth, 72)
        XCTAssertEqual(SettingsLogic.formEnvEditorHeight, 48)
        XCTAssertEqual(SettingsLogic.formCommandMaxWidth, 420)
        XCTAssertEqual(SettingsLogic.scrollGutterWidth, 14)
        XCTAssertGreaterThanOrEqual(SettingsLogic.formLabelWidth, 72)
        XCTAssertLessThanOrEqual(SettingsLogic.formLabelWidth, 88)
        XCTAssertGreaterThan(SettingsLogic.scrollGutterWidth, 0)
    }
}

private struct LlmModelOptionStub {
    let id: String
    let label: String
    let kind: String

    var asOption: LlmModelOption {
        let json = """
        {"id":"\(id)","label":"\(label)","kind":"\(kind)","available":true}
        """
        return try! JSONDecoder().decode(LlmModelOption.self, from: Data(json.utf8))
    }
}
