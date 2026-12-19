import XCTest
@testable import QuickbarKit

final class ChatEventLogTests: XCTestCase {
    func testItemsDecodeIncludingMissingPayloadAndUnknownKind() throws {
        let json = """
        {
          "id":"chat-1","title":"事件","createdAt":1,"updatedAt":2,
          "items":[
            {"ordinal":0,"kind":"message","role":"user","content":"纽约几点","createdAt":10},
            {"ordinal":1,"kind":"tool_call","role":null,"content":null,
             "payload":{"toolId":"us-time-notify","actionId":"notify-ny","label":"美国时间通知 / 纽约时间"},
             "createdAt":11},
            {"ordinal":2,"kind":"tool_result","payload":{"ok":true,"summary":"纽约 (美东) 下午 3:00","durationMs":18},"createdAt":12},
            {"ordinal":3,"kind":"tool_result","createdAt":13},
            {"ordinal":4,"kind":"future_kind","content":"skip me","createdAt":14},
            {"ordinal":5,"kind":"error","content":"模型不可用","payload":{"code":"model"},"createdAt":15},
            {"ordinal":6,"kind":"meta","payload":{"model":"pi:x","effort":"low"},"createdAt":16}
          ]
        }
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertTrue(session.itemsFieldPresent)
        XCTAssertEqual(session.items.count, 7)
        XCTAssertEqual(session.items[1].kind, "tool_call")
        XCTAssertEqual(session.items[1].payloadString("label"), "美国时间通知 / 纽约时间")
        XCTAssertNil(session.items[3].payload)
        XCTAssertEqual(session.items[2].payloadInt("durationMs"), 18)
        XCTAssertEqual(session.items[2].payloadBool("ok"), true)

        let rows = ChatEventLog.visibleRows(from: session.items)
        XCTAssertEqual(rows.map(\.item.kind), ["message", "tool_call", "tool_result", "tool_result", "error", "meta"])
        XCTAssertFalse(rows.contains(where: { $0.item.kind == "future_kind" }))
        XCTAssertEqual(rows.last?.kind, .meta)
        XCTAssertEqual(rows.last?.line.display, "模型/强度已切换：pi:x · low")
    }

    func testLegacyMessagesOnlyFallsBackToMessageRows() throws {
        let json = """
        {"id":"chat-old","title":"旧","createdAt":1,"updatedAt":1,
         "messages":[
           {"role":"user","content":"你好","createdAt":1},
           {"role":"assistant","content":"你好，我在","createdAt":2}
         ]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertFalse(session.itemsFieldPresent)
        XCTAssertTrue(session.items.isEmpty)
        let items = ChatEventLog.resolvedItems(from: session)
        XCTAssertEqual(items.map(\.kind), ["message", "message"])
        let rows = ChatEventLog.visibleRows(from: items)
        XCTAssertEqual(rows.map(\.kind), [.message, .message])
        XCTAssertEqual(rows.map(\.line.display), ["你好", "你好，我在"])
        XCTAssertEqual(ChatEventLog.messages(from: items).map(\.content), ["你好", "你好，我在"])
    }

    func testToolCallAndResultLineCopyAndTruncation() {
        let call = ChatEventItemView(
            ordinal: 1,
            kind: "tool_call",
            payload: [
                "toolId": "us-time-notify",
                "actionId": "notify-ny",
                "label": "美国时间通知 / 纽约时间",
            ],
            createdAt: 1
        )
        XCTAssertEqual(ChatEventLog.toolCallLine(for: call).display, "▸ 美国时间通知 / 纽约时间")

        let ok = ChatEventItemView(
            ordinal: 2,
            kind: "tool_result",
            payload: [
                "ok": true,
                "summary": "纽约 (美东) 下午 3:00",
                "durationMs": 18,
            ],
            createdAt: 2
        )
        XCTAssertEqual(
            ChatEventLog.toolResultLine(for: ok).display,
            "✓ 纽约 (美东) 下午 3:00  18ms"
        )

        let fail = ChatEventItemView(
            ordinal: 3,
            kind: "tool_result",
            payload: ["ok": false, "error": "工具未安装"],
            createdAt: 3
        )
        XCTAssertEqual(ChatEventLog.toolResultLine(for: fail).display, "✗ 工具未安装")

        let longSummary = String(repeating: "纽约时间结果", count: 20)
        let long = ChatEventItemView(
            ordinal: 4,
            kind: "tool_result",
            payload: ["ok": true, "summary": longSummary, "durationMs": 9],
            createdAt: 4
        )
        let truncated = ChatEventLog.toolResultLine(for: long)
        XCTAssertTrue(truncated.truncated)
        XCTAssertEqual(truncated.display.count, ChatEventLog.lineCharacterLimit)
        XCTAssertTrue(truncated.display.hasSuffix("…"))
        XCTAssertTrue(truncated.full.hasPrefix("✓ "))
        XCTAssertTrue(truncated.full.hasSuffix("  9ms"))
        XCTAssertGreaterThan(truncated.full.count, truncated.display.count)

        let longFail = ChatEventItemView(
            ordinal: 5,
            kind: "tool_result",
            payload: ["ok": false, "error": String(repeating: "失败原因", count: 30)],
            createdAt: 5
        )
        let failLine = ChatEventLog.toolResultLine(for: longFail)
        XCTAssertTrue(failLine.truncated)
        XCTAssertTrue(failLine.display.hasPrefix("✗ "))
        XCTAssertEqual(failLine.full, "✗ \(String(repeating: "失败原因", count: 30))")
    }

    func testSuggestionCardLogParams() {
        let call = ChatEventLog.toolCallPayload(
            toolId: "us-time-notify",
            actionId: "notify-ny",
            label: "美国时间通知 / 纽约时间"
        )
        XCTAssertEqual(call["toolId"] as? String, "us-time-notify")
        XCTAssertEqual(call["actionId"] as? String, "notify-ny")
        XCTAssertEqual(call["label"] as? String, "美国时间通知 / 纽约时间")
        XCTAssertNil(call["ok"])
        XCTAssertNil(call["summary"])

        let ok = ChatEventLog.toolResultPayload(
            toolId: "us-time-notify",
            actionId: "notify-ny",
            ok: true,
            summary: "纽约 (美东) …",
            durationMs: 18
        )
        XCTAssertEqual(ok["ok"] as? Bool, true)
        XCTAssertEqual(ok["summary"] as? String, "纽约 (美东) …")
        XCTAssertEqual(ok["durationMs"] as? Int, 18)
        XCTAssertNil(ok["error"])

        let fail = ChatEventLog.toolResultPayload(
            toolId: "us-time-notify",
            actionId: "notify-ny",
            ok: false,
            error: "超时",
            durationMs: 40
        )
        XCTAssertEqual(fail["ok"] as? Bool, false)
        XCTAssertEqual(fail["error"] as? String, "超时")
        XCTAssertNil(fail["summary"])

        let params = ChatEventLog.logEventParams(
            sessionId: "chat-9",
            kind: "tool_call",
            payload: call
        )
        XCTAssertEqual(params["id"] as? String, "chat-9")
        XCTAssertEqual(params["kind"] as? String, "tool_call")
        let payload = params["payload"] as? [String: Any]
        XCTAssertEqual(payload?["toolId"] as? String, "us-time-notify")
        XCTAssertTrue(params["role"] is NSNull)
        XCTAssertTrue(params["content"] is NSNull)
    }

    func testReconcileKeepsLocalEventsWhenItemsMissing() throws {
        let json = """
        {"id":"chat-1","title":"A","createdAt":1,"updatedAt":2,
         "messages":[{"role":"user","content":"hi","createdAt":1}]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        let local = ChatEventLog.resolvedItems(from: session) + [
            ChatEventItemView(
                ordinal: 1,
                kind: "tool_call",
                payload: ["toolId": "t", "actionId": "a", "label": "L"],
                createdAt: 3
            ),
        ]
        let merged = ChatEventLog.reconcile(session: session, localItems: local)
        XCTAssertEqual(merged.map(\.kind), ["message", "tool_call"])
    }

    func testMalformedItemDoesNotFailSessionDecode() throws {
        let json = """
        {"id":"chat-1","title":"A","createdAt":1,"updatedAt":1,
         "items":[1, {"ordinal":1,"kind":"message","role":"user","content":"ok","createdAt":2}]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertEqual(session.items.count, 1)
        XCTAssertEqual(session.items[0].content, "ok")
    }

    func testEmptyItemsFallsBackWhenMessagesPresent() throws {
        let json = """
        {"id":"chat-1","title":"A","createdAt":1,"updatedAt":1,
         "messages":[{"role":"user","content":"仅消息","createdAt":1}],
         "items":[]}
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        XCTAssertTrue(session.itemsFieldPresent)
        let items = ChatEventLog.resolvedItems(from: session)
        XCTAssertEqual(items.map(\.kind), ["message"])
        XCTAssertEqual(items[0].content, "仅消息")
    }

    func testExportFixtureVisibleLinesForEvidence() throws {
        let json = """
        {
          "id":"chat-fixture","title":"契约样例","createdAt":1,"updatedAt":2,
          "model":"pi:demo","effort":"low",
          "messages":[
            {"role":"user","content":"纽约现在几点","createdAt":10},
            {"role":"assistant","content":"我帮你查一下。","createdAt":11}
          ],
          "items":[
            {"ordinal":0,"kind":"message","role":"user","content":"纽约现在几点","payload":null,"createdAt":10},
            {"ordinal":1,"kind":"message","role":"assistant","content":"我帮你查一下。","createdAt":11},
            {"ordinal":2,"kind":"tool_call","role":null,"content":null,
             "payload":{"toolId":"us-time-notify","actionId":"notify-ny","label":"美国时间通知 / 纽约时间"},
             "createdAt":12},
            {"ordinal":3,"kind":"tool_result","content":"纽约 (美东)",
             "payload":{"toolId":"us-time-notify","actionId":"notify-ny","ok":true,
                        "summary":"纽约 (美东) 下午 3:00","error":null,"durationMs":18},
             "createdAt":13},
            {"ordinal":4,"kind":"tool_call","payload":{"toolId":"x","actionId":"y","label":"会失败的动作"},"createdAt":14},
            {"ordinal":5,"kind":"tool_result","payload":{"ok":false,"error":"工具未安装"},"createdAt":15},
            {"ordinal":6,"kind":"meta","payload":{"model":"pi:demo","effort":"high"},"createdAt":16},
            {"ordinal":7,"kind":"unknown_future","content":"ignore","createdAt":17}
          ]
        }
        """.data(using: .utf8)!
        let session = try JSONDecoder().decode(ChatSessionView.self, from: json)
        let lines = ChatEventLog.exportedVisibleLines(from: ChatEventLog.resolvedItems(from: session))
        XCTAssertEqual(
            lines,
            [
                "纽约现在几点",
                "我帮你查一下。",
                "▸ 美国时间通知 / 纽约时间",
                "✓ 纽约 (美东) 下午 3:00  18ms",
                "▸ 会失败的动作",
                "✗ 工具未安装",
                "模型/强度已切换：pi:demo · high",
            ]
        )

        let dir = URL(fileURLWithPath: "/tmp/quickbar-chat-events-ui", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try json.write(to: dir.appendingPathComponent("contract-fixture.json"))
        let body = lines.enumerated().map { "\($0.offset)\t\($0.element)" }.joined(separator: "\n") + "\n"
        try body.write(
            to: dir.appendingPathComponent("fixture-visible-lines.txt"),
            atomically: true,
            encoding: .utf8
        )
    }

    func testLiveChatShowDecodesWhenEvidencePresent() throws {
        let url = URL(fileURLWithPath: "/tmp/quickbar-chat-events-ui/live-chat-show.json")
        guard FileManager.default.fileExists(atPath: url.path) else {
            throw XCTSkip("live chat_show evidence not collected yet")
        }
        let data = try Data(contentsOf: url)
        let session = try JSONDecoder().decode(ChatSessionView.self, from: data)
        XCTAssertTrue(session.itemsFieldPresent)
        let lines = ChatEventLog.exportedVisibleLines(from: ChatEventLog.resolvedItems(from: session))
        XCTAssertTrue(lines.contains(where: { $0.hasPrefix("▸ ") }), "\(lines)")
        XCTAssertTrue(lines.contains(where: { $0.hasPrefix("✓ ") || $0.hasPrefix("✗ ") }), "\(lines)")
        let body = lines.enumerated().map { "\($0.offset)\t\($0.element)" }.joined(separator: "\n") + "\n"
        try body.write(
            to: URL(fileURLWithPath: "/tmp/quickbar-chat-events-ui/live-visible-lines.txt"),
            atomically: true,
            encoding: .utf8
        )
    }
}
