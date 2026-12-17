#!/usr/bin/env swift
import CryptoKit
import Foundation

enum SignerError: Error, CustomStringConvertible {
    case usage(String)
    case missingKey
    case invalidKey(String)
    case invalidSignature(String)
    case io(String)
    case verifyFailed

    var description: String {
        switch self {
        case .usage(let s): return s
        case .missingKey: return "missing QUICKBAR_UPDATE_SIGNING_KEY (or --key-file / --key-env-file)"
        case .invalidKey(let s): return "invalid key: \(s)"
        case .invalidSignature(let s): return "invalid signature: \(s)"
        case .io(let s): return s
        case .verifyFailed: return "signature verification failed"
        }
    }
}

func printUsage() {
    fputs("""
    usage:
      swift scripts/update-signer.swift keygen
      swift scripts/update-signer.swift sign --file <path> --out <sig> [--key-file <path>] [--key-env-file <path>]
      swift scripts/update-signer.swift verify --file <path> --signature-file <sig> --public-key <b64>

    Private key: base64-encoded 32-byte Curve25519 seed (QUICKBAR_UPDATE_SIGNING_KEY).
    Signature: base64-encoded 64-byte raw signature.

    """, stderr)
}

func loadPrivateKey(args: [String]) throws -> Curve25519.Signing.PrivateKey {
    var keyFile: String?
    var keyEnvFile: String?
    var i = 0
    while i < args.count {
        switch args[i] {
        case "--key-file":
            i += 1
            guard i < args.count else { throw SignerError.usage("missing --key-file value") }
            keyFile = args[i]
        case "--key-env-file":
            i += 1
            guard i < args.count else { throw SignerError.usage("missing --key-env-file value") }
            keyEnvFile = args[i]
        default:
            break
        }
        i += 1
    }

    var rawB64: String?
    if let keyFile {
        rawB64 = try String(contentsOfFile: keyFile, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines)
    } else if let keyEnvFile {
        let text = try String(contentsOfFile: keyEnvFile, encoding: .utf8)
        for line in text.split(whereSeparator: \.isNewline) {
            let s = String(line).trimmingCharacters(in: .whitespaces)
            if s.hasPrefix("QUICKBAR_UPDATE_SIGNING_KEY=") {
                rawB64 = String(s.dropFirst("QUICKBAR_UPDATE_SIGNING_KEY=".count))
                    .trimmingCharacters(in: CharacterSet(charactersIn: "\"'"))
                break
            }
        }
        if rawB64 == nil {
            rawB64 = text.trimmingCharacters(in: .whitespacesAndNewlines)
        }
    } else if let env = ProcessInfo.processInfo.environment["QUICKBAR_UPDATE_SIGNING_KEY"],
              !env.isEmpty {
        // Env may be literal key or a file path.
        let trimmed = env.trimmingCharacters(in: .whitespacesAndNewlines)
        if FileManager.default.fileExists(atPath: trimmed),
           trimmed.contains("/") || trimmed.hasPrefix(".") {
            rawB64 = try String(contentsOfFile: trimmed, encoding: .utf8)
                .trimmingCharacters(in: .whitespacesAndNewlines)
        } else {
            rawB64 = trimmed
        }
    }

    guard let b64 = rawB64, !b64.isEmpty else { throw SignerError.missingKey }
    guard let data = Data(base64Encoded: b64) else {
        throw SignerError.invalidKey("not valid base64")
    }
    guard data.count == 32 else {
        throw SignerError.invalidKey("expected 32 bytes, got \(data.count)")
    }
    return try Curve25519.Signing.PrivateKey(rawRepresentation: data)
}

func argValue(_ args: [String], _ name: String) -> String? {
    guard let idx = args.firstIndex(of: name), idx + 1 < args.count else { return nil }
    return args[idx + 1]
}

func requireArg(_ args: [String], _ name: String) throws -> String {
    guard let v = argValue(args, name) else { throw SignerError.usage("missing \(name)") }
    return v
}

func runKeygen() {
    let priv = Curve25519.Signing.PrivateKey()
    print("QUICKBAR_UPDATE_SIGNING_KEY=\(priv.rawRepresentation.base64EncodedString())")
    print("PUBLIC_KEY_BASE64=\(priv.publicKey.rawRepresentation.base64EncodedString())")
}

func runSign(args: [String]) throws {
    let file = try requireArg(args, "--file")
    let out = try requireArg(args, "--out")
    let key = try loadPrivateKey(args: args)
    let data = try Data(contentsOf: URL(fileURLWithPath: file))
    let sig = try key.signature(for: data)
    try sig.base64EncodedString().write(toFile: out, atomically: true, encoding: .utf8)
    fputs("wrote \(out)\n", stderr)
}

func runVerify(args: [String]) throws {
    let file = try requireArg(args, "--file")
    let sigFile = try requireArg(args, "--signature-file")
    let pubB64 = try requireArg(args, "--public-key")
    guard let pubData = Data(base64Encoded: pubB64), pubData.count == 32 else {
        throw SignerError.invalidKey("public key must be base64 32 bytes")
    }
    let pub = try Curve25519.Signing.PublicKey(rawRepresentation: pubData)
    let data = try Data(contentsOf: URL(fileURLWithPath: file))
    let sigB64 = try String(contentsOfFile: sigFile, encoding: .utf8)
        .trimmingCharacters(in: .whitespacesAndNewlines)
    guard let sigData = Data(base64Encoded: sigB64), sigData.count == 64 else {
        throw SignerError.invalidSignature("expected base64 64 bytes")
    }
    guard pub.isValidSignature(sigData, for: data) else {
        throw SignerError.verifyFailed
    }
    print("OK")
}

do {
    var args = Array(CommandLine.arguments.dropFirst())
    guard let cmd = args.first else {
        printUsage()
        exit(2)
    }
    args.removeFirst()
    switch cmd {
    case "keygen":
        runKeygen()
    case "sign":
        try runSign(args: args)
    case "verify":
        try runVerify(args: args)
    case "-h", "--help", "help":
        printUsage()
    default:
        printUsage()
        throw SignerError.usage("unknown command: \(cmd)")
    }
} catch {
    fputs("error: \(error)\n", stderr)
    exit(1)
}
