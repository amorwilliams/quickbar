import XCTest
@testable import QuickbarKit

final class EventStreamTests: XCTestCase {
    func testSubscribeReceivesEvents() async throws {
        let server = MockUnixServer()
        server.handler = { line in
            let id = (try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any])?["id"] as? String ?? ""
            return #"{"id":"\#(id)","ok":true,"result":{"subscribed":["tools-changed"]}}"#
        }
        server.eventLines = [
            #"{"event":"tools-changed","payload":{"reason":"test"},"seq":1}"#,
            #"{"event":"status-changed","payload":{"toolId":"splash"},"seq":2}"#,
        ]
        try server.start()
        defer { server.stop() }

        let stream = EventStream(configuration: .init(
            socketPath: server.path,
            events: ["tools-changed", "status-changed"],
            connectTimeout: 1,
            readTimeout: 2,
            backoff: [0.1]
        ))

        let exp = expectation(description: "events")
        exp.expectedFulfillmentCount = 2
        var names: [String] = []
        stream.onEvent { frame in
            names.append(frame.event)
            exp.fulfill()
        }
        stream.start()
        await fulfillment(of: [exp], timeout: 3)
        stream.stop()
        XCTAssertEqual(names.sorted(), ["status-changed", "tools-changed"].sorted())
    }

    func testReconnectAfterDrop() async throws {
        let server = MockUnixServer()
        var subscribeCount = 0
        server.handler = { line in
            subscribeCount += 1
            let id = (try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any])?["id"] as? String ?? ""
            return #"{"id":"\#(id)","ok":true,"result":{"subscribed":["tools-changed"]}}"#
        }
        server.dropAfterSubscribe = true
        server.eventLines = [#"{"event":"tools-changed","payload":{},"seq":1}"#]
        try server.start()
        defer { server.stop() }

        let stream = EventStream(configuration: .init(
            socketPath: server.path,
            connectTimeout: 1,
            readTimeout: 1,
            backoff: [0.05, 0.1]
        ))

        let reconnect = expectation(description: "reconnect")
        stream.onReconnect {
            reconnect.fulfill()
        }
        stream.start()
        await fulfillment(of: [reconnect], timeout: 3)
        stream.stop()
        XCTAssertGreaterThanOrEqual(subscribeCount, 2)
    }

    func testConnectionPhasesOnDropAndReconnect() async throws {
        let server = MockUnixServer()
        server.handler = { line in
            let id = (try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any])?["id"] as? String ?? ""
            return #"{"id":"\#(id)","ok":true,"result":{"subscribed":["tools-changed"]}}"#
        }
        server.dropAfterSubscribe = true
        try server.start()
        defer { server.stop() }

        let stream = EventStream(configuration: .init(
            socketPath: server.path,
            connectTimeout: 1,
            readTimeout: 1,
            backoff: [0.05, 0.1]
        ))

        let sawConnected = expectation(description: "phase connected")
        sawConnected.assertForOverFulfill = false
        let sawReconnect = expectation(description: "phase reconnecting")
        sawReconnect.assertForOverFulfill = false
        let lock = NSLock()
        var phases: [String] = []
        stream.onConnectionChange { phase in
            lock.lock()
            phases.append(phase.rawValue)
            lock.unlock()
            if phase == .connected {
                sawConnected.fulfill()
            }
            if phase == .reconnecting {
                sawReconnect.fulfill()
            }
        }
        stream.start()
        await fulfillment(of: [sawConnected, sawReconnect], timeout: 3)
        stream.stop()
        lock.lock()
        let snapshot = phases
        lock.unlock()
        XCTAssertTrue(snapshot.contains("connected"), "phases=\(snapshot)")
        XCTAssertTrue(
            snapshot.contains("disconnected") || snapshot.contains("reconnecting"),
            "phases=\(snapshot)"
        )
    }
}
