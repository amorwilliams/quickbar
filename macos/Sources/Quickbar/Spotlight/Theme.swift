import AppKit
import QuickbarKit

enum SpotlightChrome {
    static func appearance(for theme: ThemeStatus) -> NSAppearance? {
        switch theme.preference {
        case .light:
            return NSAppearance(named: .aqua)
        case .dark:
            return NSAppearance(named: .darkAqua)
        case .followSystem:
            return nil
        }
    }

    static func reduceTransparency() -> Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceTransparency
    }

    static func reduceMotion() -> Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    }
}

/// Flat dark/light tokens aligned with legacy `tokens.css`.
enum SpotlightTokens {
    static var isDark: Bool {
        let appearance = NSApp.effectiveAppearance
        let matched = appearance.bestMatch(from: [.darkAqua, .aqua])
        return matched == .darkAqua
    }

    /// Tint alpha over the behind-window blur. The slider's 55…100 range maps
    /// to a translucent frosted tint rather than a near-opaque fill so the
    /// NSVisualEffectView blur stays visible at the default 93.
    static func glassTintAlpha(opacityPercent: UInt8) -> CGFloat {
        let p = CGFloat(max(55, min(100, Int(opacityPercent))))
        if p <= 93 {
            return 0.08 + (p - 55) / (93 - 55) * 0.40
        }
        return 0.48 + (p - 93) / (100 - 93) * 0.27
    }

    static func surfaceFill(opacityPercent: UInt8) -> NSColor {
        let alpha = glassTintAlpha(opacityPercent: opacityPercent)
        if isDark {
            return NSColor(srgbRed: 30 / 255, green: 33 / 255, blue: 40 / 255, alpha: alpha)
        }
        return NSColor(srgbRed: 1, green: 1, blue: 1, alpha: alpha)
    }

    static func surfaceElevated(opacityPercent: UInt8) -> NSColor {
        let p = CGFloat(max(55, min(100, Int(opacityPercent)))) / 100.0
        if isDark {
            return NSColor(srgbRed: 40 / 255, green: 44 / 255, blue: 53 / 255, alpha: min(1, p + 0.02))
        }
        return NSColor(srgbRed: 238 / 255, green: 241 / 255, blue: 245 / 255, alpha: p)
    }

    static var line: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.07)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.08)
    }

    static var lineStrong: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.12)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.14)
    }

    static var text: NSColor {
        isDark
            ? NSColor(srgbRed: 232 / 255, green: 234 / 255, blue: 239 / 255, alpha: 1)
            : NSColor(srgbRed: 21 / 255, green: 25 / 255, blue: 34 / 255, alpha: 1)
    }

    static var muted: NSColor {
        isDark
            ? NSColor(srgbRed: 154 / 255, green: 163 / 255, blue: 181 / 255, alpha: 1)
            : NSColor(srgbRed: 91 / 255, green: 101 / 255, blue: 120 / 255, alpha: 1)
    }

    static var placeholder: NSColor {
        muted.withAlphaComponent(0.55)
    }

    static var accent: NSColor {
        isDark
            ? NSColor(srgbRed: 124 / 255, green: 140 / 255, blue: 255 / 255, alpha: 1)
            : NSColor(srgbRed: 79 / 255, green: 95 / 255, blue: 214 / 255, alpha: 1)
    }

    static var accentSoft: NSColor {
        accent.withAlphaComponent(isDark ? 0.16 : 0.14)
    }

    static var accentBorder: NSColor {
        accent.withAlphaComponent(isDark ? 0.42 : 0.45)
    }

    /// Selected row fill — soft system Spotlight style (no stroke).
    static var rowSelected: NSColor {
        if isDark {
            let white = NSColor.white.withAlphaComponent(0.12)
            let tint = accent.withAlphaComponent(0.12)
            return blend(white, tint, t: 0.22)
        }
        let ink = NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.06)
        let tint = accent.withAlphaComponent(0.12)
        return blend(ink, tint, t: 0.55)
    }

    static var rowHover: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.04)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.04)
    }

    static var tabTrack: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.05)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.05)
    }

    static var tabSelected: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.13)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.09)
    }

    static var iconTileFill: NSColor {
        isDark
            ? NSColor.white.withAlphaComponent(0.08)
            : NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.06)
    }

    private static func blend(_ a: NSColor, _ b: NSColor, t: CGFloat) -> NSColor {
        let t = min(1, max(0, t))
        guard let ac = a.usingColorSpace(.sRGB), let bc = b.usingColorSpace(.sRGB) else {
            return a
        }
        return NSColor(
            srgbRed: ac.redComponent * (1 - t) + bc.redComponent * t,
            green: ac.greenComponent * (1 - t) + bc.greenComponent * t,
            blue: ac.blueComponent * (1 - t) + bc.blueComponent * t,
            alpha: ac.alphaComponent * (1 - t) + bc.alphaComponent * t
        )
    }

    static func badgeColor(_ badge: ResultBadge) -> NSColor {
        switch badge {
        case .local:
            return text
        case .localSemantic:
            return NSColor(srgbRed: 56 / 255, green: 189 / 255, blue: 248 / 255, alpha: 1)
        case .aiSuggest:
            return NSColor(srgbRed: 93 / 255, green: 206 / 255, blue: 160 / 255, alpha: 1)
        case .aiCreate:
            return NSColor(srgbRed: 196 / 255, green: 160 / 255, blue: 255 / 255, alpha: 1)
        case .aiAutomation:
            return NSColor(srgbRed: 110 / 255, green: 180 / 255, blue: 220 / 255, alpha: 1)
        case .model:
            return NSColor(srgbRed: 232 / 255, green: 184 / 255, blue: 109 / 255, alpha: 1)
        case .history:
            return NSColor(srgbRed: 148 / 255, green: 163 / 255, blue: 184 / 255, alpha: 1)
        }
    }

    static func badgeSoft(_ badge: ResultBadge) -> NSColor {
        badgeColor(badge).withAlphaComponent(0.16)
    }
}
