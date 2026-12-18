import XCTest
@testable import QuickbarKit

final class V010UILogicTests: XCTestCase {
    // MARK: - Selection

    func testSearchSelectionStartsNoneAndArrowKeys() {
        XCTAssertEqual(
            SpotlightKeyboard.moveSelectionAllowingNone(current: -1, delta: 1, count: 3),
            0
        )
        XCTAssertEqual(
            SpotlightKeyboard.moveSelectionAllowingNone(current: -1, delta: -1, count: 3),
            2
        )
        XCTAssertEqual(
            SpotlightKeyboard.moveSelectionAllowingNone(current: 0, delta: 1, count: 3),
            1
        )
        XCTAssertEqual(
            SpotlightKeyboard.clampSelectionAllowingNone(-1, count: 4),
            -1
        )
        XCTAssertEqual(
            SpotlightKeyboard.clampSelectionAllowingNone(9, count: 4),
            3
        )
        XCTAssertEqual(
            SpotlightKeyboard.clampSelectionAllowingNone(0, count: 0),
            -1
        )
    }

    func testSubmitRoutesToChatWhenNoSelection() {
        XCTAssertTrue(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 5,
                selectedIndex: -1
            )
        )
        XCTAssertFalse(
            SpotlightHeight.submitRoutesToChat(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 5,
                selectedIndex: 0
            )
        )
        XCTAssertTrue(
            SpotlightHeight.shouldShowToolsSelectionHint(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 3,
                selectedIndex: -1
            )
        )
        XCTAssertFalse(
            SpotlightHeight.shouldShowToolsSelectionHint(
                tabIsTools: true,
                toolsMode: "results",
                searchHitCount: 3,
                selectedIndex: 1
            )
        )
        XCTAssertEqual(SpotlightHeight.toolsSelectionHint, "↓ 选择工具 · Enter 直接对话")
    }

    // MARK: - automation_create suggestions

    func testMapAutomationCreateCandidateByKind() {
        let candidates = [
            SuggestionCandidate(
                kind: "automation_create",
                toolId: "",
                actionId: "automation_create",
                label: "创建自动化：一分钟后提醒",
                reason: "定时提醒",
                confidence: 0.9
            ),
        ]
        let mapped = ActionSearch.mapSuggestions(candidates, tools: [])
        XCTAssertEqual(mapped.count, 1)
        XCTAssertEqual(mapped[0].kind, .automationCreate)
        XCTAssertEqual(mapped[0].source, .automationCreate)
        XCTAssertEqual(ResultBadge.from(source: mapped[0].source, kind: mapped[0].kind), .aiAutomation)
        XCTAssertEqual(ResultBadge.aiAutomation.label, "AI 建议 · 自动化")
    }

    func testMapAutomationCreateCandidateByActionIdCompat() {
        let candidates = [
            SuggestionCandidate(
                kind: "suggest",
                toolId: nil,
                actionId: "automation_create",
                label: "创建自动化：纽约时间",
                confidence: 0.8
            ),
        ]
        let mapped = ActionSearch.mapSuggestions(candidates, tools: [])
        XCTAssertEqual(mapped.first?.kind, .automationCreate)
        let validated = SuggestionValidator.validated(mapped, tools: [])
        XCTAssertEqual(validated.count, 1)
    }

    func testDecodeSuggestionCandidateSnakeCase() throws {
        let json = """
        {"kind":"automation_create","tool_id":"","action_id":"automation_create","label":"创建自动化：提醒","confidence":0.91}
        """.data(using: .utf8)!
        let c = try JSONDecoder().decode(SuggestionCandidate.self, from: json)
        XCTAssertEqual(c.kind, "automation_create")
        XCTAssertEqual(c.actionId, "automation_create")
        XCTAssertEqual(c.toolId, "")
    }

    // MARK: - quickbar-actions

    func testParseQuickbarActionsAndStrip() {
        let content = """
        可以用美国时间通知工具。

        ```quickbar-actions
        [{"kind":"run_tool","toolId":"us-time-notify","actionId":"notify-ny","label":"运行 美国时间通知 / 纽约时间"},
         {"kind":"create_automation","label":"创建自动化：一分钟后提醒纽约时间","prompt":"一分钟后告诉我纽约时间"},
         {"kind":"unknown","label":"忽略"}]
        ```
        """
        let parsed = ChatSuggestedActions.parse(content)
        XCTAssertFalse(parsed.displayText.contains("quickbar-actions"))
        XCTAssertFalse(parsed.displayText.contains("toolId"))
        XCTAssertTrue(parsed.displayText.contains("美国时间通知"))
        XCTAssertEqual(parsed.actions.count, 2)
        XCTAssertEqual(parsed.actions[0].kind, .runTool)
        XCTAssertEqual(parsed.actions[0].toolId, "us-time-notify")
        XCTAssertEqual(parsed.actions[0].actionId, "notify-ny")
        XCTAssertEqual(parsed.actions[1].kind, .createAutomation)
        XCTAssertEqual(parsed.actions[1].prompt, "一分钟后告诉我纽约时间")
    }

    func testParseQuickbarActionsSnakeCaseAndTolerant() {
        let content = """
        好的。
        ```quickbar-actions
        {"kind":"run_tool","tool_id":"us-time-notify","action_id":"notify-ny","label":"纽约时间"}
        ```
        """
        let parsed = ChatSuggestedActions.parse(content)
        XCTAssertEqual(parsed.actions.count, 1)
        XCTAssertEqual(parsed.actions[0].toolId, "us-time-notify")

        let incomplete = "前文\n```quickbar-actions\n[{\"kind\":"
        let mid = ChatSuggestedActions.parse(incomplete)
        XCTAssertTrue(mid.displayText.contains("```quickbar-actions") || mid.actions.isEmpty)
        XCTAssertTrue(mid.actions.isEmpty)

        let msg = ChatMessageView(role: "assistant", content: content, createdAt: 1)
        let display = ChatSuggestedActions.displayText(for: msg, streaming: false, isLast: true)
        XCTAssertFalse(display.contains("quickbar-actions"))
        XCTAssertEqual(ChatMessageActions.preferredCopyPayload(for: content).contains("quickbar-actions"), false)
    }

    // MARK: - chat_context / Pi prompt

    func testChatContextFallbackAndDecode() throws {
        let empty = "{}".data(using: .utf8)!
        let decoded = try JSONDecoder().decode(ChatContextView.self, from: empty)
        XCTAssertFalse(decoded.systemPrompt.isEmpty)

        let json = """
        {
          "systemPrompt":"可用能力含 us-time-notify / notify-ny",
          "nowMs": 1,
          "timezone":"Asia/Shanghai",
          "capabilities":[{"id":"us-time-notify","name":"美国时间通知","actions":[{"id":"notify-ny","label":"纽约时间"}]}]
        }
        """.data(using: .utf8)!
        let ctx = try JSONDecoder().decode(ChatContextView.self, from: json)
        XCTAssertTrue(ctx.mentionsCapability(id: "us-time-notify"))
        XCTAssertEqual(ctx.timezone, "Asia/Shanghai")

        let prompt = ChatClient.resolveAppendSystemPrompt(
            explicit: ctx.systemPrompt,
            messages: [(role: "user", content: "hi")]
        )
        XCTAssertTrue(prompt.contains("us-time-notify"))

        let args = ChatClient.piChatArguments(
            nestedProvider: "splash",
            model: "local/default",
            systemSnapshotPath: "/tmp/qb-sys.txt",
            userPrompt: "hello"
        )
        XCTAssertTrue(args.contains("--no-tools"))
        XCTAssertTrue(args.contains("--append-system-prompt"))
        XCTAssertFalse(args.contains("--tools"))
    }

    // MARK: - Agent permissions

    func testAgentPermissionParseAndEffective() {
        XCTAssertEqual(AgentPermissionMode.parse("ask"), .ask)
        XCTAssertEqual(AgentPermissionMode.parse("full-access"), .fullAccess)
        XCTAssertEqual(AgentPermissionMode.parse("full_access"), .fullAccess)
        XCTAssertEqual(AgentPermissionMode.ask.label, "请求批准")
        XCTAssertEqual(AgentPermissionMode.own.providerOverrideLabel, "使用自己的设置")

        XCTAssertEqual(
            AgentPermissionMode.effective(defaultMode: .auto, providerId: "pi", overrides: ["pi": .ask]),
            .auto
        )
        XCTAssertEqual(
            AgentPermissionMode.effective(defaultMode: .own, providerId: "pi", overrides: ["pi": .fullAccess]),
            .fullAccess
        )
        XCTAssertEqual(
            AgentPermissionMode.effective(defaultMode: .own, providerId: "pi", overrides: [:]),
            .ask
        )
        XCTAssertEqual(
            AgentPermissionMode.effective(defaultMode: .own, providerId: "pi", overrides: ["pi": .own]),
            .ask
        )
    }

    func testAgentPermissionsViewDecodeAndSetParams() throws {
        let json = """
        {"defaultMode":"own","overrides":{"pi":"ask","claude":"full-access"}}
        """.data(using: .utf8)!
        let view = try JSONDecoder().decode(AgentPermissionsView.self, from: json)
        XCTAssertEqual(view.defaultMode, .own)
        XCTAssertEqual(view.overrides["pi"], .ask)
        XCTAssertEqual(view.overrides["claude"], .fullAccess)

        let params = view.setParams(defaultMode: .ask, overrides: ["pi": .auto])
        XCTAssertEqual(params["defaultMode"] as? String, "ask")
        let overrides = params["overrides"] as? [String: String]
        XCTAssertEqual(overrides?["pi"], "auto")

        let merged = AgentPermissionsLogic.mergeOverrides(
            existing: ["pi": .ask],
            providerId: "codex",
            mode: .fullAccess
        )
        XCTAssertEqual(merged["codex"], .fullAccess)
        XCTAssertEqual(merged["pi"], .ask)
    }

    // MARK: - Automation draft response

    func testAutomationDraftResponseKinds() {
        XCTAssertEqual(
            AutomationDraftSummary.draftResponseKind(from: ["needsClarification": "几点执行？"]),
            .needsClarification("几点执行？")
        )
        XCTAssertEqual(
            AutomationDraftSummary.draftResponseKind(from: ["error": "需要可用 AgentProvider/模型", "source": "none"]),
            .error("需要可用 AgentProvider/模型")
        )
        XCTAssertEqual(
            AutomationDraftSummary.draftResponseKind(from: ["name": "提醒", "prompt": "hi"]),
            .draft
        )
        XCTAssertEqual(
            AutomationDraftSummary.automationTabSubmitAction(forIntentKind: "chat"),
            .draftAutomation
        )
        XCTAssertEqual(
            AutomationSubmitFeedback.networkSequence,
            [.automationDraft]
        )
    }
}
