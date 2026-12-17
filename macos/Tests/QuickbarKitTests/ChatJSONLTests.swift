import XCTest
@testable import QuickbarKit

final class ChatJSONLTests: XCTestCase {
    func testAppendAndReadIgnoresTruncatedLine() throws {
        let dir = FileManager.default.temporaryDirectory
            .appendingPathComponent("qb-chat-\(UUID().uuidString)", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }

        let file = dir.appendingPathComponent("chat-1.jsonl")
        try ChatJSONLStore.appendLine(to: file, object: [
            "type": "session",
            "id": "chat-1",
            "createdAt": 1,
            "model": "local/default",
        ])
        try ChatJSONLStore.appendLine(to: file, object: [
            "type": "message",
            "role": "user",
            "content": "你好",
            "createdAt": 2,
        ])
        // Truncated trailing line should be ignored by readers that parse line-by-line.
        let handle = try FileHandle(forWritingTo: file)
        try handle.seekToEnd()
        try handle.write(contentsOf: Data("{\"type\":\"message\",\"role\":\"assistant\",\"content\":\"".utf8))
        try handle.close()

        let messages = try ChatJSONLStore.readMessages(file: file)
        XCTAssertEqual(messages.count, 1)
        XCTAssertEqual(messages[0].role, "user")
        XCTAssertEqual(messages[0].content, "你好")
    }

    func testResolveProvider() {
        let splash = ChatClient.resolve(model: "splash/local/qwen")
        XCTAssertEqual(splash.0, .splash)
        let ollama = ChatClient.resolve(model: "ollama/qwen4:35b-a3b")
        XCTAssertEqual(ollama.0, .ollama)
        XCTAssertEqual(ollama.1, "qwen4:35b-a3b")
    }

    func testParseModelsPicksQwen4OverEmbed() throws {
        let json = """
        {"object":"list","data":[
          {"id":"bge-m3:latest"},
          {"id":"local/qwen3.8-27b-q8"},
          {"id":"local/qwen4-35b-a3b"}
        ]}
        """
        let ids = ChatClient.parseOpenAIModelIds(from: Data(json.utf8))
        XCTAssertEqual(ids.count, 3)
        XCTAssertTrue(ChatClient.isEmbeddingModel("bge-m3:latest"))
        XCTAssertEqual(
            ChatClient.pickChatModel(from: ids, preferred: "local/default"),
            "local/qwen4-35b-a3b"
        )
        XCTAssertEqual(
            ChatClient.matchDiscoveredModel(ids: ids, preferred: "local/qwen4"),
            "local/qwen4-35b-a3b"
        )
        XCTAssertNil(ChatClient.pickChatModel(from: ids, preferred: "local/missing-model"))
        XCTAssertTrue(ChatClient.isPlaceholderModel("local/default"))
        XCTAssertTrue(ChatClient.isPlaceholderModel("llama3.2"))
        XCTAssertFalse(ChatClient.isPlaceholderModel("local/qwen4-35b-a3b"))
    }
}
