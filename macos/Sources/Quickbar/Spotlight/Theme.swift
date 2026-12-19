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

    static func apply(_ theme: ThemeStatus, windows: [NSWindow?]) {
        let appearance = appearance(for: theme)
        NSApp.appearance = appearance
        for window in windows {
            window?.appearance = appearance
            if let window {
                window.backgroundColor = window.backgroundColor
            }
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
        let appearance = NSApp.appearance ?? NSApp.effectiveAppearance
        let matched = appearance.bestMatch(from: [.darkAqua, .aqua])
        return matched == .darkAqua
    }

    private static let light = ThemeColorLogic.spotlight(.light)
    private static let dark = ThemeColorLogic.spotlight(.dark)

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
        return ThemeAppearance.pair(
            light: NSColor(srgbRed: 1, green: 1, blue: 1, alpha: alpha),
            dark: NSColor(srgbRed: 30 / 255, green: 33 / 255, blue: 40 / 255, alpha: alpha)
        )
    }

    static func surfaceElevated(opacityPercent: UInt8) -> NSColor {
        let p = CGFloat(max(55, min(100, Int(opacityPercent)))) / 100.0
        return ThemeAppearance.pair(
            light: NSColor(srgbRed: 238 / 255, green: 241 / 255, blue: 245 / 255, alpha: p),
            dark: NSColor(srgbRed: 40 / 255, green: 44 / 255, blue: 53 / 255, alpha: min(1, p + 0.02))
        )
    }

    static var line: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.08),
            dark: NSColor.white.withAlphaComponent(0.07)
        )
    }

    static var lineStrong: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.14),
            dark: NSColor.white.withAlphaComponent(0.12)
        )
    }

    static var text: NSColor {
        ThemeAppearance.dynamic(light: light.text, dark: dark.text)
    }

    static var muted: NSColor {
        ThemeAppearance.dynamic(light: light.muted, dark: dark.muted)
    }

    static var placeholder: NSColor {
        ThemeAppearance.pair(
            light: ThemeAppearance.nsColor(light.muted),
            dark: ThemeAppearance.nsColor(dark.muted).withAlphaComponent(0.55)
        )
    }

    static var accent: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 79 / 255, green: 95 / 255, blue: 214 / 255, alpha: 1),
            dark: NSColor(srgbRed: 124 / 255, green: 140 / 255, blue: 255 / 255, alpha: 1)
        )
    }

    static var accentSoft: NSColor {
        ThemeAppearance.pair(
            light: accentResolved(dark: false).withAlphaComponent(0.14),
            dark: accentResolved(dark: true).withAlphaComponent(0.16)
        )
    }

    static var accentBorder: NSColor {
        ThemeAppearance.pair(
            light: accentResolved(dark: false).withAlphaComponent(0.45),
            dark: accentResolved(dark: true).withAlphaComponent(0.42)
        )
    }

    /// Selected row fill — soft system Spotlight style (no stroke).
    static var rowSelected: NSColor {
        ThemeAppearance.pair(
            light: {
                let ink = NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.06)
                let tint = accentResolved(dark: false).withAlphaComponent(0.12)
                return blend(ink, tint, t: 0.55)
            }(),
            dark: {
                let white = NSColor.white.withAlphaComponent(0.12)
                let tint = accentResolved(dark: true).withAlphaComponent(0.12)
                return blend(white, tint, t: 0.22)
            }()
        )
    }

    static var rowHover: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.04),
            dark: NSColor.white.withAlphaComponent(0.04)
        )
    }

    static var tabTrack: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.05),
            dark: NSColor.white.withAlphaComponent(0.05)
        )
    }

    static var tabSelected: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.09),
            dark: NSColor.white.withAlphaComponent(0.13)
        )
    }

    static var iconTileFill: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.06),
            dark: NSColor.white.withAlphaComponent(0.08)
        )
    }

    static var toastFill: NSColor {
        ThemeAppearance.dynamic(light: light.toastFill, dark: dark.toastFill)
    }

    static var toastText: NSColor {
        ThemeAppearance.dynamic(light: light.toastText, dark: dark.toastText)
    }

    static var modalScrim: NSColor {
        ThemeAppearance.dynamic(light: light.modalScrim, dark: dark.modalScrim)
    }

    static var codeBlockFill: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.05),
            dark: NSColor.white.withAlphaComponent(0.06)
        )
    }

    static var inlineCodeFill: NSColor {
        ThemeAppearance.pair(
            light: NSColor(srgbRed: 15 / 255, green: 23 / 255, blue: 42 / 255, alpha: 0.08),
            dark: NSColor.white.withAlphaComponent(0.10)
        )
    }

    static var userMessageText: NSColor {
        ThemeAppearance.pair(
            light: accentResolved(dark: false).blended(withFraction: 0.45, of: ThemeAppearance.nsColor(light.text))
                ?? ThemeAppearance.nsColor(light.text),
            dark: accentResolved(dark: true).blended(withFraction: 0.35, of: ThemeAppearance.nsColor(dark.text))
                ?? ThemeAppearance.nsColor(dark.text)
        )
    }

    static var statusSuccess: NSColor {
        ThemeAppearance.pair(light: ThemeAppearance.nsColor(light.statusSuccess), dark: .systemGreen)
    }

    static var statusFailure: NSColor {
        ThemeAppearance.pair(light: ThemeAppearance.nsColor(light.statusFailure), dark: .systemRed)
    }

    static var statusWarning: NSColor {
        ThemeAppearance.pair(light: ThemeAppearance.nsColor(light.statusWarning), dark: .systemOrange)
    }

    static var statusRunning: NSColor {
        ThemeAppearance.pair(light: ThemeAppearance.nsColor(light.statusRunning), dark: .systemBlue)
    }

    static var statusNeutral: NSColor { muted }

    private static func accentResolved(dark: Bool) -> NSColor {
        dark
            ? NSColor(srgbRed: 124 / 255, green: 140 / 255, blue: 255 / 255, alpha: 1)
            : NSColor(srgbRed: 79 / 255, green: 95 / 255, blue: 214 / 255, alpha: 1)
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
            return ThemeAppearance.dynamic(light: light.badgeLocalSemantic, dark: dark.badgeLocalSemantic)
        case .aiSuggest:
            return ThemeAppearance.dynamic(light: light.badgeAiSuggest, dark: dark.badgeAiSuggest)
        case .aiCreate:
            return ThemeAppearance.dynamic(light: light.badgeAiCreate, dark: dark.badgeAiCreate)
        case .aiAutomation:
            return ThemeAppearance.dynamic(light: light.badgeAiAutomation, dark: dark.badgeAiAutomation)
        case .model:
            return ThemeAppearance.dynamic(light: light.badgeModel, dark: dark.badgeModel)
        case .history:
            return ThemeAppearance.dynamic(light: light.badgeHistory, dark: dark.badgeHistory)
        }
    }

    static func badgeSoft(_ badge: ResultBadge) -> NSColor {
        badgeColor(badge).withAlphaComponent(0.16)
    }

    static func cg(_ color: NSColor, in view: NSView) -> CGColor {
        ThemeAppearance.cgColor(color, appearance: view.effectiveAppearance)
    }
}
