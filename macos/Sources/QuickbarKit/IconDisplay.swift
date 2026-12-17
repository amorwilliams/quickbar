import Foundation

/// Resolve tool icon presentation without leaking raw asset filenames.
public enum IconDisplay {
    public static let bannedFilenames: Set<String> = [
        "icon.svg", "splash.svg", "icon.png", "splash.png", "icon.icns",
    ]

    public static func isBannedFilename(_ raw: String?) -> Bool {
        guard let raw else { return false }
        let name = (raw as NSString).lastPathComponent.lowercased()
        return bannedFilenames.contains(name)
    }

    /// Prefer glyph, then data/http URL; never return bare svg/png filenames as text.
    public static func presentation(iconUrl: String?, iconGlyph: String?, fallbackIcon: String?) -> IconPresentation {
        if let glyph = iconGlyph?.trimmingCharacters(in: .whitespacesAndNewlines), !glyph.isEmpty {
            if !isIdentifierWord(glyph) {
                return .glyph(glyph)
            }
        }
        if let url = iconUrl?.trimmingCharacters(in: .whitespacesAndNewlines), !url.isEmpty {
            if url.hasPrefix("data:") || url.hasPrefix("http://") || url.hasPrefix("https://") || url.hasPrefix("file://") {
                return .url(url)
            }
            if !isBannedFilename(url) {
                return .url(url)
            }
        }
        if let fallback = fallbackIcon?.trimmingCharacters(in: .whitespacesAndNewlines), !fallback.isEmpty {
            if isBannedFilename(fallback) || isIdentifierWord(fallback) {
                return .placeholder
            }
            // Single emoji / short glyph stored in legacy `icon` field.
            if fallback.count <= 4, !fallback.contains("/") {
                return .glyph(fallback)
            }
        }
        return .placeholder
    }

    /// Words such as SF Symbol names ("clock") are not displayable glyphs;
    /// they fall back to the initial-letter tile instead.
    public static func isIdentifierWord(_ raw: String) -> Bool {
        let s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        guard s.count > 1 else { return false }
        return s.unicodeScalars.allSatisfy { ch in
            let v = ch.value
            return (v >= 48 && v <= 57) || (v >= 65 && v <= 90) || (v >= 97 && v <= 122)
                || ch == "_" || ch == "-" || ch == "."
        }
    }
}

public enum IconPresentation: Equatable, Sendable {
    case glyph(String)
    case url(String)
    case placeholder
}
