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
            return .glyph(glyph)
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
            if isBannedFilename(fallback) {
                return .placeholder
            }
            // Single emoji / short glyph stored in legacy `icon` field.
            if fallback.count <= 4, !fallback.contains("/") {
                return .glyph(fallback)
            }
        }
        return .placeholder
    }
}

public enum IconPresentation: Equatable, Sendable {
    case glyph(String)
    case url(String)
    case placeholder
}
