import Foundation

public enum UpdateInstaller {
    public struct TargetValidation: Equatable, Sendable {
        public let appURL: URL
        public let parentWritable: Bool
    }

    public static func validateInstallTarget(_ appURL: URL) throws -> TargetValidation {
        let path = appURL.standardizedFileURL.path
        guard path.hasSuffix(".app") else {
            throw QuickbarUpdateError.notAppBundle(path)
        }
        if path.contains("/AppTranslocation/") {
            throw QuickbarUpdateError.translocated
        }
        // Dev `swift run` executable is not an .app bundle path typically; still guard.
        let fm = FileManager.default
        var isDir: ObjCBool = false
        guard fm.fileExists(atPath: path, isDirectory: &isDir), isDir.boolValue else {
            throw QuickbarUpdateError.notAppBundle(path)
        }
        let parent = appURL.deletingLastPathComponent()
        guard fm.isWritableFile(atPath: parent.path) else {
            throw QuickbarUpdateError.permissionDenied(parent.path)
        }
        return TargetValidation(appURL: appURL, parentWritable: true)
    }

    /// Pure function: generate the helper shell script body (positional args).
    /// Args: $1=staged $2=target $3=backup $4=app_pid $5=daemon_pid $6=log
    public static func makeHelperScript() -> String {
        """
        #!/bin/sh
        set -eu
        STAGED="$1"
        TARGET="$2"
        BACKUP="$3"
        APP_PID="${4:-0}"
        DAEMON_PID="${5:-0}"
        LOG="$6"

        log() {
          echo "$(date '+%Y-%m-%dT%H:%M:%S%z') $*" >>"$LOG" 2>/dev/null || true
        }

        rollback() {
          log "rollback: $*"
          if [ -d "$BACKUP" ]; then
            rm -rf "$TARGET" 2>/dev/null || true
            mv "$BACKUP" "$TARGET" 2>/dev/null || true
          fi
        }

        log "helper start staged=$STAGED target=$TARGET backup=$BACKUP app_pid=$APP_PID daemon_pid=$DAEMON_PID"

        # Wait for app to exit
        if [ "$APP_PID" != "0" ] && [ "$APP_PID" != "" ]; then
          i=0
          while kill -0 "$APP_PID" 2>/dev/null; do
            i=$((i + 1))
            if [ "$i" -gt 50 ]; then
              log "app pid $APP_PID still alive after wait"
              break
            fi
            sleep 0.2
          done
        fi

        # Stop daemon gently
        if [ "$DAEMON_PID" != "0" ] && [ "$DAEMON_PID" != "" ]; then
          if kill -0 "$DAEMON_PID" 2>/dev/null; then
            kill -TERM "$DAEMON_PID" 2>/dev/null || true
            j=0
            while kill -0 "$DAEMON_PID" 2>/dev/null; do
              j=$((j + 1))
              if [ "$j" -gt 25 ]; then
                kill -KILL "$DAEMON_PID" 2>/dev/null || true
                break
              fi
              sleep 0.2
            done
          fi
        fi

        if ! /usr/bin/codesign --verify --deep --strict "$STAGED"; then
          log "staged codesign failed"
          exit 1
        fi

        if [ -e "$BACKUP" ]; then
          rm -rf "$BACKUP"
        fi
        if ! mv "$TARGET" "$BACKUP"; then
          log "backup mv failed"
          exit 1
        fi

        if ! /usr/bin/ditto "$STAGED" "$TARGET"; then
          log "ditto failed"
          rollback "ditto"
          exit 1
        fi

        /usr/bin/xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null || true

        if ! /usr/bin/codesign --verify --deep --strict "$TARGET"; then
          log "target codesign failed after install"
          rollback "codesign"
          exit 1
        fi

        log "install ok; opening"
        /usr/bin/open "$TARGET" || true
        exit 0
        """
    }

    public struct InstallRequest: Sendable {
        public var prepared: PreparedUpdate
        public var currentAppURL: URL
        public var appPID: Int32
        public var daemonPID: Int32?
        public var logURL: URL

        public init(
            prepared: PreparedUpdate,
            currentAppURL: URL,
            appPID: Int32 = ProcessInfo.processInfo.processIdentifier,
            daemonPID: Int32? = nil,
            logURL: URL
        ) {
            self.prepared = prepared
            self.currentAppURL = currentAppURL
            self.appPID = appPID
            self.daemonPID = daemonPID
            self.logURL = logURL
        }
    }

    /// Writes helper script and launches it detached. Caller should then terminate the app.
    @discardableResult
    public static func install(_ request: InstallRequest) throws -> URL {
        _ = try validateInstallTarget(request.currentAppURL)

        let fm = FileManager.default
        let helperDir = URL(fileURLWithPath: "/tmp")
            .appendingPathComponent("quickbar-update-\(UUID().uuidString)", isDirectory: true)
        try fm.createDirectory(at: helperDir, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        let helperURL = helperDir.appendingPathComponent("helper.sh")
        let script = makeHelperScript()
        try script.write(to: helperURL, atomically: true, encoding: .utf8)
        try fm.setAttributes([.posixPermissions: 0o700], ofItemAtPath: helperURL.path)

        let backupName = ".\(request.currentAppURL.deletingPathExtension().lastPathComponent).quickbar-backup"
        let backupURL = request.currentAppURL.deletingLastPathComponent().appendingPathComponent(backupName)

        // Ensure log directory exists
        try fm.createDirectory(
            at: request.logURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
        if !fm.fileExists(atPath: request.logURL.path) {
            fm.createFile(atPath: request.logURL.path, contents: nil)
        }

        let daemonPID = request.daemonPID.map(String.init) ?? "0"
        let args = [
            helperURL.path,
            request.prepared.stagedAppURL.path,
            request.currentAppURL.path,
            backupURL.path,
            String(request.appPID),
            daemonPID,
            request.logURL.path,
        ]

        // Detached: nohup sh helper ... &
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        let quoted = args.map { shellQuote($0) }.joined(separator: " ")
        process.arguments = ["-c", "nohup /bin/sh \(quoted) >/dev/null 2>&1 &"]
        try process.run()
        // Give the shell a moment to spawn nohup
        Thread.sleep(forTimeInterval: 0.05)
        return helperURL
    }

    public static func defaultLogURL(env: [String: String] = ProcessInfo.processInfo.environment) -> URL {
        QuickbarPaths.dataDir(env: env)
            .appendingPathComponent("logs", isDirectory: true)
            .appendingPathComponent("update.log")
    }

    private static func shellQuote(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}
