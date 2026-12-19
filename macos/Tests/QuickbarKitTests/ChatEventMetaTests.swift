import XCTest
@testable import QuickbarKit

final class ChatEventMetaTests: XCTestCase {
    func testThreeConsecutiveMetasMergeIntoOneLine() {
        let items = [
            ChatEventItemView(ordinal: 0, kind: "message", role: "user", content: "你好", createdAt: 1),
            ChatEventItemView(ordinal: 1, kind: "meta", payload: ["model": "pi:a"], createdAt: 2),
            ChatEventItemView(ordinal: 2, kind: "meta", payload: ["effort": "low"], createdAt: 3),
            ChatEventItemView(ordinal: 3, kind: "meta", payload: ["model": "pi:bailian/qwen", "effort": "low"], createdAt: 4),
            ChatEventItemView(ordinal: 4, kind: "message", role: "assistant", content: "在", createdAt: 5),
        ]
        let rows = ChatEventLog.visibleRows(from: items)
        XCTAssertEqual(rows.map(\.kind), [.message, .meta, .message])
        XCTAssertEqual(rows[1].line.display, "模型/强度已切换：pi:bailian/qwen · low")
        XCTAssertEqual(ChatEventLog.exportedVisibleLines(from: items).filter { $0.hasPrefix("模型") }.count, 1)
    }

    func testMetaSeparatedByMessageStaysTwoLines() {
        let items = [
            ChatEventItemView(ordinal: 0, kind: "meta", payload: ["model": "pi:a", "effort": "high"], createdAt: 1),
            ChatEventItemView(ordinal: 1, kind: "message", role: "user", content: "中间消息", createdAt: 2),
            ChatEventItemView(ordinal: 2, kind: "meta", payload: ["effort": "low"], createdAt: 3),
            ChatEventItemView(ordinal: 3, kind: "message", role: "assistant", content: "好", createdAt: 4),
        ]
        let rows = ChatEventLog.visibleRows(from: items)
        XCTAssertEqual(rows.map(\.kind), [.meta, .message, .meta, .message])
        XCTAssertEqual(rows[0].line.display, "模型/强度已切换：pi:a · high")
        XCTAssertEqual(rows[2].line.display, "模型/强度已切换：low")
    }

    func testMetaCopyDegradesWhenModelOrEffortMissing() {
        XCTAssertEqual(
            ChatEventLog.metaLineCopy(model: "pi:bailian/qwen", effort: "low"),
            "模型/强度已切换：pi:bailian/qwen · low"
        )
        XCTAssertEqual(
            ChatEventLog.metaLineCopy(model: "pi:x", effort: nil),
            "模型/强度已切换：pi:x"
        )
        XCTAssertEqual(
            ChatEventLog.metaLineCopy(model: nil, effort: "medium"),
            "模型/强度已切换：medium"
        )
        XCTAssertEqual(
            ChatEventLog.metaLineCopy(model: "  ", effort: ""),
            "模型/强度已切换"
        )
        XCTAssertEqual(
            ChatEventLog.metaLineCopy(model: nil, effort: nil),
            "模型/强度已切换"
        )
    }

    func testMetaDoesNotAffectLastAssistantCopySource() {
        let items = [
            ChatEventItemView(ordinal: 0, kind: "message", role: "user", content: "问", createdAt: 1),
            ChatEventItemView(ordinal: 1, kind: "message", role: "assistant", content: "答", createdAt: 2),
            ChatEventItemView(ordinal: 2, kind: "meta", payload: ["model": "pi:z"], createdAt: 3),
        ]
        let messages = ChatEventLog.messages(from: items)
        XCTAssertEqual(ChatMessageActions.lastAssistantContent(in: messages), "答")
        XCTAssertEqual(ChatEventLog.visibleRows(from: items).last?.kind, .meta)
    }

    func testLiveChatShowMetaLinesWhenEvidencePresent() throws {
        let dir = URL(fileURLWithPath: "/tmp/quickbar-history-filters", isDirectory: true)
        let metaURL = dir.appendingPathComponent("live-chat-meta.json")
        let plainURL = dir.appendingPathComponent("live-chat-plain.json")
        guard FileManager.default.fileExists(atPath: metaURL.path),
              FileManager.default.fileExists(atPath: plainURL.path)
        else {
            throw XCTSkip("live chat_show evidence not collected yet")
        }
        let metaSession = try JSONDecoder().decode(ChatSessionView.self, from: Data(contentsOf: metaURL))
        let plainSession = try JSONDecoder().decode(ChatSessionView.self, from: Data(contentsOf: plainURL))
        let metaLines = ChatEventLog.exportedVisibleLines(from: ChatEventLog.resolvedItems(from: metaSession))
        let plainLines = ChatEventLog.exportedVisibleLines(from: ChatEventLog.resolvedItems(from: plainSession))
        XCTAssertTrue(metaLines.contains(where: { $0.hasPrefix("模型/强度已切换") }), "\(metaLines)")
        XCTAssertFalse(plainLines.contains(where: { $0.hasPrefix("模型/强度已切换") }), "\(plainLines)")
        let body = """
        meta-session:
        \(metaLines.enumerated().map { "\($0.offset)\t\($0.element)" }.joined(separator: "\n"))

        plain-session:
        \(plainLines.enumerated().map { "\($0.offset)\t\($0.element)" }.joined(separator: "\n"))
        """
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try body.write(to: dir.appendingPathComponent("chat-visible-lines.txt"), atomically: true, encoding: .utf8)
    }
}
