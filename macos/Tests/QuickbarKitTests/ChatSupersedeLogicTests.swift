import XCTest
@testable import QuickbarKit

final class ChatSupersedeLogicTests: XCTestCase {
    func testResolveUsesOldAndNewOrdinalsFromFixture() throws {
        let shown = try decodeSession("""
        {
          "id":"chat-regen","title":"重生","createdAt":1,"updatedAt":9,
          "items":[
            {"ordinal":0,"kind":"message","role":"user","content":"写个函数","createdAt":10},
            {"ordinal":1,"kind":"message","role":"assistant","content":"旧回复","createdAt":11},
            {"ordinal":2,"kind":"message","role":"assistant","content":"新回复","createdAt":12}
          ]
        }
        """)
        let old = ChatMessageView(role: "assistant", content: "旧回复", createdAt: 11)
        let resolved = ChatSupersedeLogic.resolve(
            sessionId: shown.id,
            itemsFieldPresent: shown.itemsFieldPresent,
            items: shown.items,
            oldMessage: old,
            newContent: "新回复"
        )
        guard case .request(let request) = resolved else {
            return XCTFail("expected request, got \(resolved)")
        }
        XCTAssertEqual(request.sessionId, "chat-regen")
        XCTAssertEqual(request.ordinal, 1)
        XCTAssertEqual(request.supersededBy, 2)
        XCTAssertEqual(request.params["id"] as? String, "chat-regen")
        XCTAssertEqual(request.params["ordinal"] as? Int, 1)
        XCTAssertEqual(request.params["supersededBy"] as? Int, 2)
    }

    func testMissingOrdinalSkipsCall() throws {
        let shown = try decodeSession("""
        {
          "id":"chat-legacy","title":"旧会话","createdAt":1,"updatedAt":2,
          "items":[
            {"kind":"message","role":"user","content":"你好","createdAt":10},
            {"kind":"message","role":"assistant","content":"旧回复","createdAt":11},
            {"kind":"message","role":"assistant","content":"新回复","createdAt":12}
          ]
        }
        """)
        XCTAssertFalse(shown.items[1].ordinalPresent)
        let resolved = ChatSupersedeLogic.resolve(
            sessionId: shown.id,
            itemsFieldPresent: shown.itemsFieldPresent,
            items: shown.items,
            oldMessage: ChatMessageView(role: "assistant", content: "旧回复", createdAt: 11),
            newContent: "新回复"
        )
        XCTAssertEqual(resolved, .skip(.missingOldOrdinal))

        let messagesOnly = try decodeSession("""
        {"id":"chat-old","title":"旧","createdAt":1,"updatedAt":1,
         "messages":[
           {"role":"user","content":"你好","createdAt":1},
           {"role":"assistant","content":"旧回复","createdAt":2}
         ]}
        """)
        XCTAssertFalse(messagesOnly.itemsFieldPresent)
        let skipped = ChatSupersedeLogic.resolve(
            sessionId: messagesOnly.id,
            itemsFieldPresent: messagesOnly.itemsFieldPresent,
            items: messagesOnly.items,
            oldMessage: ChatMessageView(role: "assistant", content: "旧回复", createdAt: 2),
            newContent: "新回复"
        )
        XCTAssertEqual(skipped, .skip(.missingItems))
    }

    func testPersistFailureIsSilentAndValidationDoesNotRetry() async {
        let request = ChatSupersedeLogic.ResolveResult.request(
            ChatSupersedeLogic.Request(sessionId: "chat-regen", ordinal: 1, supersededBy: 2)
        )

        var calls = 0
        let transport = await ChatSupersedeLogic.persist(resolved: request) { _ in
            calls += 1
            throw IPCError.timeout
        }
        XCTAssertEqual(calls, 2)
        XCTAssertEqual(transport, .failedSilent(retried: true, validation: false))

        var validationCalls = 0
        let missing = await ChatSupersedeLogic.persist(resolved: request) { _ in
            validationCalls += 1
            throw IPCError.remote("message not found: ordinal 1", code: nil)
        }
        XCTAssertEqual(validationCalls, 1)
        XCTAssertEqual(missing, .failedSilent(retried: false, validation: true))

        var recorded: [[String: Any]] = []
        let ok = await ChatSupersedeLogic.persist(resolved: request) { req in
            recorded.append(req.params)
        }
        XCTAssertEqual(ok, .succeeded(ChatSupersedeLogic.Request(sessionId: "chat-regen", ordinal: 1, supersededBy: 2)))
        XCTAssertEqual(recorded.count, 1)
        XCTAssertEqual(recorded[0]["ordinal"] as? Int, 1)
        XCTAssertEqual(recorded[0]["supersededBy"] as? Int, 2)

        var skippedCalls = 0
        let skipped = await ChatSupersedeLogic.persist(resolved: .skip(.missingOldOrdinal)) { _ in
            skippedCalls += 1
        }
        XCTAssertEqual(skippedCalls, 0)
        XCTAssertEqual(skipped, .skipped(.missingOldOrdinal))
    }

    func testValidationErrorClassification() {
        XCTAssertTrue(ChatSupersedeLogic.isValidationError("message not found: ordinal 9"))
        XCTAssertTrue(ChatSupersedeLogic.isValidationError("supersededBy must be greater than ordinal"))
        XCTAssertFalse(ChatSupersedeLogic.shouldRetry(errorMessage: "message not found: ordinal 9", alreadyRetried: false))
        XCTAssertTrue(ChatSupersedeLogic.shouldRetry(errorMessage: "IPC timeout", alreadyRetried: false))
        XCTAssertFalse(ChatSupersedeLogic.shouldRetry(errorMessage: "IPC timeout", alreadyRetried: true))
    }

    private func decodeSession(_ json: String) throws -> ChatSessionView {
        try JSONDecoder().decode(ChatSessionView.self, from: Data(json.utf8))
    }
}
