import XCTest
@testable import QuickbarKit

final class IPCClientTests: XCTestCase {
    func testPingListRunAndId() async throws {
        let server = MockUnixServer()
        server.handler = { line in
            guard let data = line.data(using: .utf8),
                  let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let method = obj["method"] as? String,
                  let id = obj["id"] as? String
            else {
                return #"{"ok":false,"error":"bad"}"#
            }
            switch method {
            case "ping":
                return #"{"id":"\#(id)","ok":true,"result":{"service":"quickbar","version":"0.5.0","protocol":2}}"#
            case "list_tools":
                return #"{"id":"\#(id)","ok":true,"result":[]}"#
            case "health_summary":
                return #"{"id":"\#(id)","ok":true,"result":{"daemon":{"pid":9,"version":"0.12.0","uptimeSecs":72,"protocol":2},"db":{"schema":3,"sizeBytes":0,"rows":{"automations":0,"runs":0,"chat_sessions":0,"chat_messages":0,"audit_log":0,"confirmation_tokens":0}},"automation":{"enabled":0,"needsConfirmation":0,"expiredPending":0,"lastRunAt":null},"engines":{"splash":"unknown","ollama":"stopped"},"problems":[]}}"#
            case "run":
                return #"{"id":"\#(id)","ok":true,"result":{"tool_id":"t","action_id":"a","ok":true,"message":"done"}}"#
            default:
                return #"{"id":"\#(id)","ok":false,"error":"unknown","code":"unknown_method"}"#
            }
        }
        try server.start()
        defer { server.stop() }

        let client = IPCClient(configuration: .init(socketPath: server.path, connectTimeout: 1))
        let ping: PingResult = try await client.ping()
        XCTAssertEqual(ping.service, "quickbar")
        XCTAssertEqual(ping.protocolVersion, 2)

        let tools: [ToolView] = try await client.listTools()
        XCTAssertEqual(tools.count, 0)

        let health = try await client.healthSummary()
        XCTAssertEqual(health.daemon.pid, 9)
        XCTAssertEqual(health.db.sizeBytes, 0)
        XCTAssertEqual(health.engines.ollama, "stopped")

        let result = try await client.run(tool: "t", action: "a")
        XCTAssertEqual(result.message, "done")
    }

    func testRemoteError() async throws {
        let server = MockUnixServer()
        server.handler = { line in
            let id = (try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any])?["id"] as? String ?? ""
            return #"{"id":"\#(id)","ok":false,"error":"nope","code":"invalid_params"}"#
        }
        try server.start()
        defer { server.stop() }
        let client = IPCClient(configuration: .init(socketPath: server.path))
        do {
            let _: PingResult = try await client.ping()
            XCTFail("expected error")
        } catch let IPCError.remote(msg, code) {
            XCTAssertEqual(msg, "nope")
            XCTAssertEqual(code, "invalid_params")
        }
    }

    func testTimeout() async throws {
        let server = MockUnixServer()
        server.handler = { _ in
            Thread.sleep(forTimeInterval: 1.5)
            return #"{"ok":true,"result":{"service":"quickbar"}}"#
        }
        try server.start()
        defer { server.stop() }
        let client = IPCClient(configuration: .init(
            socketPath: server.path,
            connectTimeout: 1,
            defaultReadTimeout: 0.15,
            methodTimeouts: ["ping": 0.15]
        ))
        do {
            let _: PingResult = try await client.ping(timeout: 0.15)
            XCTFail("expected timeout")
        } catch IPCError.timeout {
            // ok
        }
    }

    func testLineTooLarge() throws {
        // Avoid writing 16MiB in CI; exercise the same limit with a smaller cap.
        let server = MockUnixServer()
        server.handler = { _ in
            let payload = String(repeating: "x", count: 8_000)
            return "{\"ok\":true,\"result\":\"\(payload)\"}"
        }
        try server.start()
        defer { server.stop() }

        let sock = UnixSocket()
        try sock.connect(path: server.path, timeout: 1)
        try sock.writeLine(#"{"id":"1","method":"ping","params":{}}"#, timeout: 1)
        do {
            _ = try sock.readLine(timeout: 2, maxBytes: 1024)
            XCTFail("expected lineTooLarge")
        } catch UnixSocket.Error.lineTooLarge {
            // ok
        }
    }

    func testNotRunning() async {
        let client = IPCClient(configuration: .init(
            socketPath: "/tmp/qb-missing-\(getpid()).sock",
            connectTimeout: 0.2
        ))
        do {
            let _: PingResult = try await client.ping(timeout: 0.2)
            XCTFail("expected notRunning")
        } catch IPCError.notRunning {
            // ok
        } catch IPCError.timeout {
            // acceptable
        } catch IPCError.transport {
            // acceptable
        } catch {
            XCTFail("unexpected \(error)")
        }
    }
}
