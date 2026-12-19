import XCTest
@testable import QuickbarKit

final class EventStreamReconnectLogicTests: XCTestCase {
    func testBackoffSequenceFirstFiveAndCap() {
        let expected: [TimeInterval] = [0.5, 1, 2, 4, 8, 15, 15, 15]
        XCTAssertEqual(EventStreamReconnectBackoff.previewDelays(count: 8), expected)

        var backoff = EventStreamReconnectBackoff()
        var got: [TimeInterval] = []
        for _ in 0..<8 {
            got.append(backoff.nextDelay())
        }
        XCTAssertEqual(got, expected)
        XCTAssertEqual(backoff.attempt, 8)
    }

    func testBackoffResetsAfterSuccess() {
        var backoff = EventStreamReconnectBackoff()
        XCTAssertEqual(backoff.nextDelay(), 0.5)
        XCTAssertEqual(backoff.nextDelay(), 1)
        XCTAssertEqual(backoff.nextDelay(), 2)
        backoff.reset()
        XCTAssertEqual(backoff.attempt, 0)
        XCTAssertEqual(backoff.nextDelay(), 0.5)
        XCTAssertEqual(backoff.nextDelay(), 1)
    }

    func testBannerStateMachineCopyAndDuration() {
        var machine = EventStreamBannerMachine()
        XCTAssertEqual(machine.phase, .hidden)
        XCTAssertNil(machine.message)

        machine.handle(.disconnected)
        XCTAssertEqual(machine.phase, .disconnected)
        XCTAssertEqual(machine.message, "与后台服务断开，正在重连…")
        XCTAssertNil(machine.visibleDuration)

        machine.handle(.reconnecting)
        XCTAssertEqual(machine.phase, .reconnecting)
        XCTAssertEqual(machine.message, "与后台服务断开，正在重连…")

        machine.handle(.connected)
        XCTAssertEqual(machine.phase, .connected)
        XCTAssertEqual(machine.message, "已重新连接")
        XCTAssertEqual(machine.visibleDuration, 1.5)

        machine.handle(.flashElapsed)
        XCTAssertEqual(machine.phase, .hidden)
        XCTAssertNil(machine.message)
        XCTAssertFalse(machine.isVisible)
    }

    func testBannerIgnoresFirstConnect() {
        var machine = EventStreamBannerMachine()
        machine.apply(connection: .connecting)
        machine.apply(connection: .connected)
        XCTAssertEqual(machine.phase, .hidden)
        XCTAssertNil(machine.message)
    }

    func testBannerFromConnectionPhases() {
        var machine = EventStreamBannerMachine()
        machine.apply(connection: .connected)
        machine.apply(connection: .disconnected)
        XCTAssertEqual(machine.message, EventStreamBannerMachine.reconnectingCopy)
        machine.apply(connection: .reconnecting)
        XCTAssertEqual(machine.phase, .reconnecting)
        machine.apply(connection: .connected)
        XCTAssertEqual(machine.message, EventStreamBannerMachine.connectedCopy)
        machine.handle(.flashElapsed)
        XCTAssertEqual(machine.phase, .hidden)
    }

    func testStreamingChatDoesNotReplaceTranscript() {
        XCTAssertFalse(EventStreamRefreshLogic.shouldReplaceChatTranscript(streaming: true))
        XCTAssertTrue(EventStreamRefreshLogic.shouldReplaceChatTranscript(streaming: false))
        XCTAssertEqual(
            EventStreamRefreshLogic.refreshTargets(chatStreaming: true),
            ["automations", "automation-latest-runs", "chat-runtime-status", "chat-status-only"]
        )
        XCTAssertTrue(
            EventStreamRefreshLogic.refreshTargets(chatStreaming: false).contains("chat-session")
        )
    }

    func testBannerFixtureExport() throws {
        var machine = EventStreamBannerMachine()
        var lines: [String] = ["hidden: \(machine.exportLine())"]
        machine.handle(.disconnected)
        lines.append("disconnected: \(machine.exportLine())")
        machine.handle(.reconnecting)
        lines.append("reconnecting: \(machine.exportLine())")
        machine.handle(.connected)
        lines.append("connected: \(machine.exportLine())")
        machine.handle(.flashElapsed)
        lines.append("hidden-after-flash: \(machine.exportLine())")
        lines.append("backoff: \(EventStreamReconnectBackoff.previewDelays().map { String($0) }.joined(separator: ","))")

        let dir = URL(fileURLWithPath: "/tmp/quickbar-stability", isDirectory: true)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        try lines.joined(separator: "\n").write(
            to: dir.appendingPathComponent("event-stream-banner.txt"),
            atomically: true,
            encoding: .utf8
        )
        XCTAssertTrue(lines[1].contains("disconnected"))
        XCTAssertTrue(lines[3].contains("1.5s"))
    }
}
