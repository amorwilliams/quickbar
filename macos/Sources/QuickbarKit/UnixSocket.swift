import Foundation

#if canImport(Darwin)
import Darwin
#endif

/// POSIX Unix-domain stream socket with timeouts and line-oriented framing.
public final class UnixSocket: @unchecked Sendable {
    public static let maxResponseLineBytes = 16 * 1024 * 1024

    public enum Error: Swift.Error, Equatable, LocalizedError {
        case pathTooLong
        case connectFailed(errno: Int32)
        case connectTimeout
        case writeFailed(errno: Int32)
        case writeTimeout
        case readFailed(errno: Int32)
        case readTimeout
        case closed
        case lineTooLarge
        case invalidUTF8

        public var errorDescription: String? {
            switch self {
            case .pathTooLong: return "Unix socket path too long"
            case .connectFailed(let e): return "connect failed: \(e)"
            case .connectTimeout: return "connect timeout"
            case .writeFailed(let e): return "write failed: \(e)"
            case .writeTimeout: return "write timeout"
            case .readFailed(let e): return "read failed: \(e)"
            case .readTimeout: return "read timeout"
            case .closed: return "socket closed"
            case .lineTooLarge: return "response line exceeds 16 MiB"
            case .invalidUTF8: return "invalid UTF-8 in socket stream"
            }
        }
    }

    private var fd: Int32 = -1
    private var leftover = Data()

    public var isConnected: Bool { fd >= 0 }

    public init() {}

    deinit {
        close()
    }

    public func connect(path: String, timeout: TimeInterval) throws {
        close()
        let sock = socket(AF_UNIX, SOCK_STREAM, 0)
        guard sock >= 0 else {
            throw Error.connectFailed(errno: errno)
        }
        var one: Int32 = 1
        _ = setsockopt(sock, SOL_SOCKET, SO_NOSIGPIPE, &one, socklen_t(MemoryLayout<Int32>.size))
        setNonBlocking(sock, true)

        var addr = sockaddr_un()
        addr.sun_family = sa_family_t(AF_UNIX)
        let pathBytes = path.utf8CString
        guard pathBytes.count <= MemoryLayout.size(ofValue: addr.sun_path) else {
            Darwin.close(sock)
            throw Error.pathTooLong
        }
        withUnsafeMutablePointer(to: &addr.sun_path) { ptr in
            ptr.withMemoryRebound(to: CChar.self, capacity: pathBytes.count) { dst in
                pathBytes.withUnsafeBufferPointer { src in
                    dst.update(from: src.baseAddress!, count: pathBytes.count)
                }
            }
        }

        let addrLen = socklen_t(
            MemoryLayout<sockaddr_un>.size
                - MemoryLayout.size(ofValue: addr.sun_path)
                + pathBytes.count
        )
        let connectResult = withUnsafePointer(to: &addr) { ptr in
            ptr.withMemoryRebound(to: sockaddr.self, capacity: 1) { sa in
                Darwin.connect(sock, sa, addrLen)
            }
        }
        if connectResult != 0 {
            if errno != EINPROGRESS && errno != EALREADY {
                let e = errno
                Darwin.close(sock)
                throw Error.connectFailed(errno: e)
            }
            try poll(fd: sock, events: Int16(POLLOUT), timeout: timeout, kind: .connect)
            var soError: Int32 = 0
            var len = socklen_t(MemoryLayout<Int32>.size)
            getsockopt(sock, SOL_SOCKET, SO_ERROR, &soError, &len)
            if soError != 0 {
                Darwin.close(sock)
                throw Error.connectFailed(errno: soError)
            }
        }
        setNonBlocking(sock, false)
        self.fd = sock
        leftover.removeAll(keepingCapacity: false)
    }

    public func writeLine(_ line: String, timeout: TimeInterval) throws {
        guard fd >= 0 else { throw Error.closed }
        var data = Data(line.utf8)
        if !line.hasSuffix("\n") {
            data.append(0x0A)
        }
        var offset = 0
        while offset < data.count {
            try poll(fd: fd, events: Int16(POLLOUT), timeout: timeout, kind: .write)
            let written: Int = data.withUnsafeBytes { raw in
                let base = raw.bindMemory(to: UInt8.self).baseAddress!
                return Darwin.write(fd, base.advanced(by: offset), data.count - offset)
            }
            if written < 0 {
                if errno == EINTR { continue }
                throw Error.writeFailed(errno: errno)
            }
            if written == 0 { throw Error.closed }
            offset += written
        }
    }

    /// Read until newline. Caps at `maxBytes` (default 16 MiB).
    public func readLine(timeout: TimeInterval, maxBytes: Int = UnixSocket.maxResponseLineBytes) throws -> String {
        guard fd >= 0 else { throw Error.closed }
        var buffer = leftover
        leftover.removeAll(keepingCapacity: false)

        while true {
            if let nl = buffer.firstIndex(of: 0x0A) {
                let lineData = buffer.subdata(in: 0..<nl)
                let restStart = buffer.index(after: nl)
                leftover = buffer.subdata(in: restStart..<buffer.endIndex)
                guard let s = String(data: lineData, encoding: .utf8) else {
                    throw Error.invalidUTF8
                }
                return s
            }
            if buffer.count > maxBytes {
                throw Error.lineTooLarge
            }

            try poll(fd: fd, events: Int16(POLLIN), timeout: timeout, kind: .read)
            var chunk = [UInt8](repeating: 0, count: 64 * 1024)
            let n = Darwin.read(fd, &chunk, chunk.count)
            if n < 0 {
                if errno == EINTR { continue }
                throw Error.readFailed(errno: errno)
            }
            if n == 0 {
                if buffer.isEmpty { throw Error.closed }
                // EOF mid-line: return remaining without requiring newline
                leftover.removeAll()
                guard let s = String(data: buffer, encoding: .utf8) else {
                    throw Error.invalidUTF8
                }
                return s
            }
            buffer.append(contentsOf: chunk.prefix(n))
            if buffer.count > maxBytes {
                throw Error.lineTooLarge
            }
        }
    }

    public func close() {
        if fd >= 0 {
            Darwin.close(fd)
            fd = -1
        }
        leftover.removeAll(keepingCapacity: false)
    }

    private enum PollKind { case connect, read, write }

    private func poll(fd: Int32, events: Int16, timeout: TimeInterval, kind: PollKind) throws {
        var pfd = pollfd(fd: fd, events: events, revents: 0)
        let ms: Int32
        if timeout.isInfinite || timeout < 0 {
            ms = -1
        } else {
            ms = Int32(max(1, Int((timeout * 1000.0).rounded())))
        }
        while true {
            let rc = Darwin.poll(&pfd, 1, ms)
            if rc < 0 {
                if errno == EINTR { continue }
                switch kind {
                case .connect: throw Error.connectFailed(errno: errno)
                case .read: throw Error.readFailed(errno: errno)
                case .write: throw Error.writeFailed(errno: errno)
                }
            }
            if rc == 0 {
                switch kind {
                case .connect: throw Error.connectTimeout
                case .read: throw Error.readTimeout
                case .write: throw Error.writeTimeout
                }
            }
            if (pfd.revents & Int16(POLLERR | POLLHUP | POLLNVAL)) != 0 {
                throw Error.closed
            }
            return
        }
    }

    private func setNonBlocking(_ fd: Int32, _ enabled: Bool) {
        let flags = fcntl(fd, F_GETFL, 0)
        guard flags >= 0 else { return }
        if enabled {
            _ = fcntl(fd, F_SETFL, flags | O_NONBLOCK)
        } else {
            _ = fcntl(fd, F_SETFL, flags & ~O_NONBLOCK)
        }
    }
}
