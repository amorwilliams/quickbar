import XCTest
@testable import QuickbarKit

final class ChatMarkdownRenderTests: XCTestCase {
    func testParseFenceWithLanguage() {
        let blocks = ChatMarkdownRender.parseBlocks("见下：\n```swift\nprint(1)\n```\n完")
        XCTAssertEqual(blocks.count, 3)
        XCTAssertEqual(blocks[0], .prose("见下：\n"))
        guard case .code(let code) = blocks[1] else {
            return XCTFail("expected code block")
        }
        XCTAssertEqual(code.language, "swift")
        XCTAssertEqual(code.code, "print(1)")
        XCTAssertTrue(code.isClosed)
        XCTAssertEqual(blocks[2], .prose("完"))
    }

    func testParseFenceWithoutLanguage() {
        let blocks = ChatMarkdownRender.parseBlocks("```\nplain\n```")
        XCTAssertEqual(blocks.count, 1)
        guard case .code(let code) = blocks[0] else {
            return XCTFail("expected code block")
        }
        XCTAssertNil(code.language)
        XCTAssertEqual(code.code, "plain")
        XCTAssertTrue(code.isClosed)
    }

    func testParseUnclosedFenceWhileStreaming() {
        let blocks = ChatMarkdownRender.parseBlocks("前言\n```python\nprint(1)\nprint(2)")
        XCTAssertEqual(blocks.count, 2)
        XCTAssertEqual(blocks[0], .prose("前言\n"))
        guard case .code(let code) = blocks[1] else {
            return XCTFail("expected unclosed code block")
        }
        XCTAssertEqual(code.language, "python")
        XCTAssertEqual(code.code, "print(1)\nprint(2)")
        XCTAssertFalse(code.isClosed)
        // Streaming must not duplicate the fence as prose.
        XCTAssertFalse(blocks.contains(.prose("```python\nprint(1)\nprint(2)")))
    }

    func testParseMultipleFences() {
        let text = """
        a
        ```js
        one()
        ```
        mid
        ```
        two()
        ```
        z
        """
        let blocks = ChatMarkdownRender.parseBlocks(text)
        let codes = blocks.compactMap { block -> ChatMarkdownRender.CodeBlock? in
            if case .code(let code) = block { return code }
            return nil
        }
        XCTAssertEqual(codes.count, 2)
        XCTAssertEqual(codes[0].language, "js")
        XCTAssertEqual(codes[0].code, "one()")
        XCTAssertNil(codes[1].language)
        XCTAssertEqual(codes[1].code, "two()")
    }

    func testParseInlineCode() {
        let spans = ChatMarkdownRender.parseInline("调用 `print(1)` 即可")
        XCTAssertEqual(
            spans,
            [
                .text("调用 "),
                .inlineCode("print(1)"),
                .text(" 即可"),
            ]
        )
        // Unclosed inline stays plain so streaming does not flicker.
        XCTAssertEqual(
            ChatMarkdownRender.parseInline("调用 `print"),
            [.text("调用 `print")]
        )
    }

    func testFoldCollapsesOverTwelveLinesAndExpandShowsAll() {
        let lines = (1...15).map { "line\($0)" }
        let code = lines.joined(separator: "\n")
        XCTAssertEqual(ChatMarkdownRender.lineCount(code), 15)

        let collapsed = ChatMarkdownRender.fold(code, expanded: false)
        XCTAssertTrue(collapsed.collapsed)
        XCTAssertEqual(collapsed.totalLines, 15)
        XCTAssertEqual(ChatMarkdownRender.lineCount(collapsed.text), 12)
        XCTAssertEqual(collapsed.text, lines.prefix(12).joined(separator: "\n"))
        XCTAssertEqual(ChatMarkdownRender.expandLabel(lineCount: 15), "展开全部（15 行）")

        let expanded = ChatMarkdownRender.fold(code, expanded: true)
        XCTAssertFalse(expanded.collapsed)
        XCTAssertEqual(ChatMarkdownRender.lineCount(expanded.text), 15)
        XCTAssertEqual(expanded.text, code)

        let short = ChatMarkdownRender.fold("a\nb", expanded: false)
        XCTAssertFalse(short.collapsed)
        XCTAssertEqual(short.totalLines, 2)
    }

    func testLinkDetectionHttpHttpsBareDomainAndEmail() {
        let http = ChatMarkdownRender.detectLinks(in: "打开 http://example.com/a 看看")
        XCTAssertEqual(http.map(\.url), ["http://example.com/a"])

        let https = ChatMarkdownRender.detectLinks(in: "见 https://quickbar.dev/docs。")
        XCTAssertEqual(https.map(\.url), ["https://quickbar.dev/docs"])
        XCTAssertEqual(https.map(\.display), ["https://quickbar.dev/docs"])

        let bare = ChatMarkdownRender.detectLinks(in: "访问 example.com 或 www.foo.dev")
        XCTAssertTrue(bare.isEmpty, "bare domains must not be linked")

        let email = ChatMarkdownRender.detectLinks(in: "写信给 team@example.com")
        XCTAssertTrue(email.isEmpty, "emails must not be linked")

        let mixed = ChatMarkdownRender.parseInline(
            "文档 https://example.com 与 `https://in-code.example` 以及 foo@bar.com"
        )
        XCTAssertEqual(
            mixed,
            [
                .text("文档 "),
                .link(display: "https://example.com", url: "https://example.com"),
                .text(" 与 "),
                .inlineCode("https://in-code.example"),
                .text(" 以及 foo@bar.com"),
            ]
        )
    }

    func testCopyPayloadKeepsOriginalText() {
        let original = "见 https://example.com\n```swift\nprint(1)\n```"
        XCTAssertEqual(ChatMarkdownRender.copyPayload(originalContent: original), original)
        XCTAssertFalse(ChatMarkdownRender.copyPayload(originalContent: original).contains("\u{200B}"))
    }

    func testRegenerateContextExcludesOldReplyAndReplaces() {
        let messages = [
            ChatMessageView(role: "user", content: "写个函数", createdAt: 1),
            ChatMessageView(role: "assistant", content: "旧回复 print(1)", createdAt: 2),
            ChatMessageView(role: "user", content: "再改一下", createdAt: 3),
            ChatMessageView(role: "assistant", content: "第二轮旧回复", createdAt: 4),
        ]
        let plan = ChatRegenerateLogic.plan(
            messages: messages,
            assistantIndex: 3,
            streaming: false,
            model: "pi/demo",
            effort: "high",
            sessionId: "sess-1",
            now: 99
        )
        XCTAssertNotNil(plan)
        XCTAssertEqual(plan?.context.map(\.content), ["写个函数", "旧回复 print(1)", "再改一下"])
        XCTAssertFalse(plan?.context.contains(where: { $0.content == "第二轮旧回复" }) ?? true)
        XCTAssertEqual(plan?.preservedModel, "pi/demo")
        XCTAssertEqual(plan?.preservedEffort, "high")
        XCTAssertEqual(plan?.preservedSessionId, "sess-1")

        var replaced = messages
        ChatRegenerateLogic.apply(plan!, to: &replaced)
        XCTAssertEqual(replaced.count, 4)
        XCTAssertEqual(replaced.last?.role, "assistant")
        XCTAssertEqual(replaced.last?.content, "")
        XCTAssertFalse(replaced.contains(where: { $0.content == "第二轮旧回复" }))
        // Replace, not append: last-turn regenerate keeps prefix + placeholder.
        XCTAssertEqual(replaced.count, messages.count)
        XCTAssertNotEqual(replaced.count, messages.count + 1)

        let earlier = ChatRegenerateLogic.plan(
            messages: messages,
            assistantIndex: 1,
            streaming: false,
            model: "pi/demo",
            effort: "high",
            sessionId: "sess-1",
            now: 100
        )
        XCTAssertEqual(earlier?.context.map(\.content), ["写个函数"])
        var earlierReplaced = messages
        ChatRegenerateLogic.apply(earlier!, to: &earlierReplaced)
        XCTAssertEqual(earlierReplaced.count, 2)
        XCTAssertEqual(earlierReplaced.map(\.role), ["user", "assistant"])
        XCTAssertEqual(earlierReplaced.last?.content, "")
        XCTAssertFalse(earlierReplaced.contains(where: { $0.content == "旧回复 print(1)" }))

        XCTAssertNil(
            ChatRegenerateLogic.plan(
                messages: messages,
                assistantIndex: 3,
                streaming: true,
                model: "pi/demo",
                effort: "high",
                sessionId: "sess-1",
                now: 99
            )
        )
    }

    func testRetryOnlyOnFailureRegenerateOnNormalReply() {
        XCTAssertTrue(
            ChatRegenerateLogic.showsRetry(
                streaming: false,
                hasErrorBanner: true,
                lastAssistantContent: "⚠️ 失败"
            )
        )
        XCTAssertFalse(
            ChatRegenerateLogic.showsRetry(
                streaming: false,
                hasErrorBanner: false,
                lastAssistantContent: "正常回复"
            )
        )
        XCTAssertFalse(
            ChatRegenerateLogic.showsRetry(
                streaming: true,
                hasErrorBanner: true,
                lastAssistantContent: "⚠️ 失败"
            )
        )
        XCTAssertTrue(
            ChatRegenerateLogic.showsRegenerate(
                role: "assistant",
                content: "正常回复",
                streaming: false
            )
        )
        XCTAssertFalse(
            ChatRegenerateLogic.showsRegenerate(
                role: "assistant",
                content: "正常回复",
                streaming: true
            )
        )
        XCTAssertFalse(
            ChatRegenerateLogic.showsRegenerate(
                role: "assistant",
                content: "⚠️ 失败",
                streaming: false
            )
        )
        XCTAssertFalse(
            ChatRegenerateLogic.showsRegenerate(
                role: "user",
                content: "你好",
                streaming: false
            )
        )
    }

    func testFixtureExportWritesRenderStructureAndButtons() throws {
        let content = """
        打开 https://example.com/docs ，裸域名 example.com 和邮箱 help@example.com 。
        行内 `let x = 1`。
        ```swift
        \((1...13).map { "print(\($0))" }.joined(separator: "\n"))
        ```
        未链接 www.foo.dev
        """
        let message = ChatMessageView(role: "assistant", content: content, createdAt: 10)
        let collapsed = ChatTranscriptSnapshot.export(
            message: message,
            streaming: false,
            isLast: true
        )
        XCTAssertEqual(collapsed.side, "leading")
        XCTAssertEqual(collapsed.copyText, content)
        XCTAssertTrue(collapsed.regenerateVisible)
        XCTAssertFalse(collapsed.retryVisible)
        XCTAssertEqual(collapsed.links.map(\.url), ["https://example.com/docs"])
        XCTAssertEqual(collapsed.links.first?.tooltip, "https://example.com/docs")
        XCTAssertEqual(collapsed.codeCopyButtons.count, 1)
        XCTAssertEqual(collapsed.codeCopyButtons[0].title, "复制")
        XCTAssertFalse(collapsed.codeCopyButtons[0].payload.contains("```"))
        XCTAssertEqual(collapsed.expandButtons.count, 1)
        XCTAssertEqual(collapsed.expandButtons[0].title, "展开全部（13 行）")
        XCTAssertEqual(collapsed.expandButtons[0].visibleLines, 12)
        XCTAssertFalse(collapsed.expandButtons[0].expanded)
        XCTAssertTrue(collapsed.lines.contains("inline:let x = 1"))
        XCTAssertTrue(collapsed.lines.contains("link:https://example.com/docs"))
        XCTAssertTrue(collapsed.lines.contains("code-lang:swift"))
        XCTAssertEqual(collapsed.lines.filter { $0.hasPrefix("code:") }.count, 12)

        let expanded = ChatTranscriptSnapshot.export(
            message: message,
            streaming: false,
            isLast: true,
            expandedBlockIndexes: [0]
        )
        XCTAssertEqual(expanded.expandButtons[0].visibleLines, 13)
        XCTAssertTrue(expanded.expandButtons[0].expanded)
        XCTAssertEqual(expanded.lines.filter { $0.hasPrefix("code:") }.count, 13)

        let streaming = ChatTranscriptSnapshot.export(
            message: ChatMessageView(
                role: "assistant",
                content: "前言\n```swift\nprint(1)",
                createdAt: 11
            ),
            streaming: true,
            isLast: true
        )
        XCTAssertFalse(streaming.regenerateVisible)
        XCTAssertTrue(streaming.lines.contains("code-closed:false"))
        XCTAssertTrue(streaming.lines.contains("code:print(1)"))

        let dir = URL(fileURLWithPath: "/tmp/quickbar-chat-render", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        try encoder.encode(collapsed).write(to: dir.appendingPathComponent("fixture-collapsed.json"))
        try encoder.encode(expanded).write(to: dir.appendingPathComponent("fixture-expanded.json"))
        try encoder.encode(streaming).write(to: dir.appendingPathComponent("fixture-streaming.json"))

        var text = "collapsed lines:\n"
        text += collapsed.lines.joined(separator: "\n")
        text += "\n\nbuttons:\n"
        text += "copy=\(collapsed.codeCopyButtons.map(\.title).joined(separator: ","))\n"
        text += "expand=\(collapsed.expandButtons.map(\.title).joined(separator: ","))\n"
        text += "regenerate=\(collapsed.regenerateVisible)\n"
        text += "retry=\(collapsed.retryVisible)\n"
        text += "links=\(collapsed.links.map(\.url).joined(separator: ","))\n"
        try text.write(
            to: dir.appendingPathComponent("fixture-render.txt"),
            atomically: true,
            encoding: .utf8
        )
    }
}
