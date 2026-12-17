import CryptoKit
import Foundation

public enum UpdateVerifier {
    public typealias ProcessRunner = (_ executable: String, _ arguments: [String]) throws -> (exitCode: Int32, stdout: String, stderr: String)

    public static func sha256Hex(_ data: Data) -> String {
        let digest = SHA256.hash(data: data)
        return digest.map { String(format: "%02x", $0) }.joined()
    }

    public static func verifySHA256(data: Data, expectedHex: String) throws {
        let expected = expectedHex.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard expected.count == 64, expected.allSatisfy({ $0.isHexDigit }) else {
            throw QuickbarUpdateError.checksumMismatch
        }
        let actual = sha256Hex(data)
        guard actual == expected else {
            throw QuickbarUpdateError.checksumMismatch
        }
    }

    public static func verifyEd25519(data: Data, signatureBase64: String, publicKeyBase64: String) throws {
        let sigTrim = signatureBase64.trimmingCharacters(in: .whitespacesAndNewlines)
        let pubTrim = publicKeyBase64.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let sigData = Data(base64Encoded: sigTrim) else {
            throw QuickbarUpdateError.signatureInvalid("签名不是合法 base64")
        }
        guard sigData.count == 64 else {
            throw QuickbarUpdateError.signatureInvalid("签名长度应为 64 字节")
        }
        guard let pubData = Data(base64Encoded: pubTrim) else {
            throw QuickbarUpdateError.signatureInvalid("公钥不是合法 base64")
        }
        guard pubData.count == 32 else {
            throw QuickbarUpdateError.signatureInvalid("公钥长度应为 32 字节")
        }
        let publicKey: Curve25519.Signing.PublicKey
        do {
            publicKey = try Curve25519.Signing.PublicKey(rawRepresentation: pubData)
        } catch {
            throw QuickbarUpdateError.signatureInvalid("无法解析公钥")
        }
        guard publicKey.isValidSignature(sigData, for: data) else {
            throw QuickbarUpdateError.signatureInvalid("Ed25519 验签未通过")
        }
    }

    public static func validateAppBundle(
        at appURL: URL,
        expectedVersion: String,
        bundleId: String = "com.quickbar.desktop"
    ) throws {
        let fm = FileManager.default
        let contents = appURL.appendingPathComponent("Contents", isDirectory: true)
        let plistURL = contents.appendingPathComponent("Info.plist")
        guard fm.fileExists(atPath: plistURL.path) else {
            throw QuickbarUpdateError.bundleValidationFailed("缺少 Info.plist")
        }
        guard let plist = NSDictionary(contentsOf: plistURL) as? [String: Any] else {
            throw QuickbarUpdateError.bundleValidationFailed("无法读取 Info.plist")
        }
        let id = plist["CFBundleIdentifier"] as? String
        guard id == bundleId else {
            throw QuickbarUpdateError.bundleValidationFailed("bundle id 不匹配（期望 \(bundleId)，实际 \(id ?? "nil")）")
        }
        let short = plist["CFBundleShortVersionString"] as? String
        guard short == expectedVersion else {
            throw QuickbarUpdateError.bundleValidationFailed("版本不匹配（期望 \(expectedVersion)，实际 \(short ?? "nil")）")
        }
        let macos = contents.appendingPathComponent("MacOS", isDirectory: true)
        for name in ["Quickbar", "quickbar-daemon", "quickbar-cli", "quickbar-app"] {
            let path = macos.appendingPathComponent(name).path
            guard fm.isExecutableFile(atPath: path) else {
                throw QuickbarUpdateError.bundleValidationFailed("缺少可执行文件 \(name)")
            }
        }
    }

    public static func verifyCodesign(
        at appURL: URL,
        runner: ProcessRunner = UpdateVerifier.defaultRunner
    ) throws {
        let result = try runner("/usr/bin/codesign", [
            "--verify", "--deep", "--strict", "--verbose=2", appURL.path,
        ])
        guard result.exitCode == 0 else {
            let detail = result.stderr.isEmpty ? result.stdout : result.stderr
            throw QuickbarUpdateError.codesignFailed(detail.isEmpty ? "exit \(result.exitCode)" : detail)
        }
    }

    public static func defaultRunner(_ executable: String, _ arguments: [String]) throws -> (exitCode: Int32, stdout: String, stderr: String) {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: executable)
        process.arguments = arguments
        let out = Pipe()
        let err = Pipe()
        process.standardOutput = out
        process.standardError = err
        try process.run()
        process.waitUntilExit()
        let stdout = String(data: out.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        let stderr = String(data: err.fileHandleForReading.readDataToEndOfFile(), encoding: .utf8) ?? ""
        return (process.terminationStatus, stdout, stderr)
    }
}

private extension Character {
    var isHexDigit: Bool {
        ("0"..."9").contains(self) || ("a"..."f").contains(self) || ("A"..."F").contains(self)
    }
}
