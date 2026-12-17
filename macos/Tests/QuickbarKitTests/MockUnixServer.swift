import Foundation
import Darwin

/// Minimal AF_UNIX NDJSON mock for IPC / EventStream tests.
final class MockUnixServer {
    let path: String
    private var listenFD: Int32 = -1
    private var thread: Thread?
    private let lock = NSLock()
    var handler: ((String) -> String)?
    /// After subscribe ack, push these event lines on that connection.
    var eventLines: [String] = []
    var dropAfterSubscribe = false
    private var stopFlag = false
    private var ready = false

    init() {
        // Keep path short: sockaddr_un.sun_path is ~104 bytes on macOS.
        path = "/tmp/qb-\(getpid())-\(UInt32.random(in: 0...UInt32.max)).sock"
        unlink(path)
    }

    deinit {
        stop()
    }

    func start() throws {
        stopFlag = false
        ready = false
        unlink(path)
        let fd = socket(AF_UNIX, SOCK_STREAM, 0)
        guard fd >= 0 else { throw NSError(domain: "mock", code: 1) }
        var one: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))

        var addr = sockaddr_un()
        memset(&addr, 0, MemoryLayout<sockaddr_un>.size)
        addr.sun_family = sa_family_t(AF_UNIX)
        let bytes = path.utf8CString
        guard bytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            Darwin.close(fd)
            throw NSError(domain: "mock", code: 10, userInfo: [NSLocalizedDescriptionKey: "path too long"])
        }
        withUnsafeMutablePointer(to: &addr.sun_path) { ptr in
            ptr.withMemoryRebound(to: CChar.self, capacity: bytes.count) { dst in
                bytes.withUnsafeBufferPointer { src in
                    dst.update(from: src.baseAddress!, count: bytes.count)
                }
            }
        }
        let len = socklen_t(MemoryLayout<sockaddr_un>.size)
        let bindRC = withUnsafePointer(to: &addr) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(fd, $0, len)
            }
        }
        guard bindRC == 0 else {
            let e = errno
            Darwin.close(fd)
            throw NSError(domain: "mock", code: 2, userInfo: [NSLocalizedDescriptionKey: "bind \(e)"])
        }
        guard listen(fd, 8) == 0 else {
            Darwin.close(fd)
            unlink(path)
            throw NSError(domain: "mock", code: 3)
        }
        listenFD = fd
        ready = true

        let t = Thread { [weak self] in
            self?.acceptLoop()
        }
        t.qualityOfService = .userInitiated
        thread = t
        t.start()
        // Brief settle so accept is waiting.
        Thread.sleep(forTimeInterval: 0.02)
    }

    func stop() {
        stopFlag = true
        ready = false
        if listenFD >= 0 {
            Darwin.close(listenFD)
            listenFD = -1
        }
        unlink(path)
    }

    private func acceptLoop() {
        while !stopFlag {
            var addr = sockaddr_storage()
            var len: socklen_t = socklen_t(MemoryLayout<sockaddr_storage>.size)
            let client = withUnsafeMutablePointer(to: &addr) {
                $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                    accept(listenFD, $0, &len)
                }
            }
            if client < 0 {
                if errno == EINTR { continue }
                break
            }
            DispatchQueue.global().async {
                self.handleClient(client)
            }
        }
    }

    private func handleClient(_ fd: Int32) {
        defer { Darwin.close(fd) }
        var nosig: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &nosig, socklen_t(MemoryLayout<Int32>.size))
        var buffer = Data()
        var chunk = [UInt8](repeating: 0, count: 8192)
        while true {
            let n = read(fd, &chunk, chunk.count)
            if n <= 0 { return }
            buffer.append(contentsOf: chunk.prefix(n))
            while let nl = buffer.firstIndex(of: 0x0A) {
                let lineData = buffer.subdata(in: 0..<nl)
                buffer = buffer.subdata(in: buffer.index(after: nl)..<buffer.endIndex)
                guard let line = String(data: lineData, encoding: .utf8) else { continue }
                let response: String
                lock.lock()
                response = handler?(line) ?? #"{"ok":false,"error":"no handler"}"#
                let events = eventLines
                let drop = dropAfterSubscribe
                lock.unlock()
                writeLine(fd, response)

                if line.contains("\"subscribe\"") {
                    if drop { return }
                    for ev in events {
                        writeLine(fd, ev)
                    }
                    while !stopFlag {
                        var pfd = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
                        let rc = poll(&pfd, 1, 200)
                        if rc < 0 { return }
                        if rc > 0 {
                            let m = read(fd, &chunk, chunk.count)
                            if m <= 0 { return }
                        }
                    }
                    return
                }
            }
        }
    }

    private func writeLine(_ fd: Int32, _ line: String) {
        var data = Data(line.utf8)
        if !line.hasSuffix("\n") { data.append(0x0A) }
        var offset = 0
        while offset < data.count {
            let written = data.withUnsafeBytes { raw -> Int in
                write(fd, raw.baseAddress!.advanced(by: offset), data.count - offset)
            }
            if written <= 0 { return }
            offset += written
        }
    }
}
