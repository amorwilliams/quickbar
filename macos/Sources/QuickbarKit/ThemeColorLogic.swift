import Foundation

/// Appearance-independent colour tables and WCAG helpers for Settings / Spotlight.
/// UI layers wrap these values in `NSColor` dynamic providers.
public enum ThemeColorLogic {
    public enum Appearance: String, Equatable, Sendable {
        case light
        case dark
    }

    public struct RGB: Equatable, Sendable {
        public var r: Double
        public var g: Double
        public var b: Double
        public var a: Double

        public init(_ r: Double, _ g: Double, _ b: Double, _ a: Double = 1) {
            self.r = r
            self.g = g
            self.b = b
            self.a = a
        }

        public static func hex(_ value: UInt32, alpha: Double = 1) -> RGB {
            RGB(
                Double((value >> 16) & 0xFF) / 255,
                Double((value >> 8) & 0xFF) / 255,
                Double(value & 0xFF) / 255,
                alpha
            )
        }

        /// Average of sRGB channels — matches simple screenshot luma sampling.
        public var averageLuma: Double { (r + g + b) / 3 }

        public var relativeLuminance: Double {
            func lin(_ c: Double) -> Double {
                c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
            }
            return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
        }

        public func contrastRatio(against other: RGB) -> Double {
            let l1 = relativeLuminance
            let l2 = other.relativeLuminance
            let lighter = max(l1, l2)
            let darker = min(l1, l2)
            return (lighter + 0.05) / (darker + 0.05)
        }

        /// Source-over composite onto an opaque background.
        public func composited(over background: RGB) -> RGB {
            let alpha = min(1, max(0, a))
            return RGB(
                r * alpha + background.r * (1 - alpha),
                g * alpha + background.g * (1 - alpha),
                b * alpha + background.b * (1 - alpha),
                1
            )
        }
    }

    public struct SettingsPalette: Equatable, Sendable {
        public var windowBackground: RGB
        public var sidebarBackground: RGB
        public var contentBackground: RGB
        public var cardFill: RGB
        public var rowHover: RGB
        public var selectionFill: RGB
        public var divider: RGB
        public var sidebarDivider: RGB
        public var inputFill: RGB
        public var secondaryButtonFill: RGB
        public var hintFill: RGB
        public var bodyText: RGB
        public var secondaryText: RGB
        public var statusSuccess: RGB
        public var statusFailure: RGB
        public var statusWarning: RGB
        public var statusRunning: RGB
    }

    public struct SpotlightPalette: Equatable, Sendable {
        public var surface: RGB
        public var surfaceElevated: RGB
        public var text: RGB
        public var muted: RGB
        public var tabTrack: RGB
        public var tabSelected: RGB
        public var rowHover: RGB
        public var rowSelected: RGB
        public var iconTileFill: RGB
        public var toastFill: RGB
        public var toastText: RGB
        public var modalScrim: RGB
        public var badgeLocal: RGB
        public var badgeLocalSemantic: RGB
        public var badgeAiSuggest: RGB
        public var badgeAiCreate: RGB
        public var badgeAiAutomation: RGB
        public var badgeModel: RGB
        public var badgeHistory: RGB
        public var statusSuccess: RGB
        public var statusFailure: RGB
        public var statusWarning: RGB
        public var statusRunning: RGB
    }

    public static func settings(_ appearance: Appearance) -> SettingsPalette {
        switch appearance {
        case .light:
            return SettingsPalette(
                windowBackground: .hex(0xF5F5F7),
                sidebarBackground: .hex(0xEBEBF0),
                contentBackground: .hex(0xF5F5F7),
                cardFill: .hex(0xFFFFFF),
                rowHover: RGB(0, 0, 0, 0.05),
                selectionFill: RGB(0, 0, 0, 0.08),
                divider: RGB(0, 0, 0, 0.10),
                sidebarDivider: RGB(0, 0, 0, 0.12),
                inputFill: RGB(0, 0, 0, 0.06),
                secondaryButtonFill: RGB(0, 0, 0, 0.08),
                hintFill: RGB(0.20, 0.37, 0.84, 0.10),
                bodyText: .hex(0x1D1D1F),
                secondaryText: .hex(0x5C5C62),
                statusSuccess: .hex(0x166534),
                statusFailure: .hex(0xB91C1C),
                statusWarning: .hex(0xB45309),
                statusRunning: .hex(0x1D4ED8)
            )
        case .dark:
            // Preserve the existing dark Settings look (calibrated window + white overlays).
            let window = RGB(0.10, 0.10, 0.11)
            return SettingsPalette(
                windowBackground: window,
                sidebarBackground: RGB(1, 1, 1, 0.03).composited(over: window),
                contentBackground: window,
                cardFill: RGB(1, 1, 1, 0.055).composited(over: window),
                rowHover: RGB(1, 1, 1, 0.06),
                selectionFill: RGB(1, 1, 1, 0.12),
                divider: RGB(1, 1, 1, 0.08),
                sidebarDivider: RGB(1, 1, 1, 0.06),
                inputFill: RGB(1, 1, 1, 0.06),
                secondaryButtonFill: RGB(1, 1, 1, 0.08),
                hintFill: RGB(0.49, 0.55, 1.0, 0.12),
                bodyText: .hex(0xF5F5F7),
                secondaryText: .hex(0x98989D),
                statusSuccess: .hex(0x30D158),
                statusFailure: .hex(0xFF453A),
                statusWarning: .hex(0xFF9F0A),
                statusRunning: .hex(0x0A84FF)
            )
        }
    }

    public static func spotlight(_ appearance: Appearance) -> SpotlightPalette {
        switch appearance {
        case .light:
            return SpotlightPalette(
                surface: .hex(0xFFFFFF),
                surfaceElevated: .hex(0xEEF1F5),
                text: .hex(0x151922),
                muted: .hex(0x5B6578),
                tabTrack: RGB(15 / 255, 23 / 255, 42 / 255, 0.05),
                tabSelected: RGB(15 / 255, 23 / 255, 42 / 255, 0.09),
                rowHover: RGB(15 / 255, 23 / 255, 42 / 255, 0.04),
                rowSelected: RGB(15 / 255, 23 / 255, 42 / 255, 0.08),
                iconTileFill: RGB(15 / 255, 23 / 255, 42 / 255, 0.06),
                toastFill: RGB(28 / 255, 28 / 255, 30 / 255, 0.92),
                toastText: .hex(0xFFFFFF),
                modalScrim: RGB(0, 0, 0, 0.18),
                badgeLocal: .hex(0x151922),
                badgeLocalSemantic: .hex(0x0369A1),
                badgeAiSuggest: .hex(0x0F766E),
                badgeAiCreate: .hex(0x6D28D9),
                badgeAiAutomation: .hex(0x1D4ED8),
                badgeModel: .hex(0x92400E),
                badgeHistory: .hex(0x475569),
                statusSuccess: .hex(0x166534),
                statusFailure: .hex(0xB91C1C),
                statusWarning: .hex(0xB45309),
                statusRunning: .hex(0x1D4ED8)
            )
        case .dark:
            return SpotlightPalette(
                surface: RGB(30 / 255, 33 / 255, 40 / 255),
                surfaceElevated: RGB(40 / 255, 44 / 255, 53 / 255),
                text: RGB(232 / 255, 234 / 255, 239 / 255),
                muted: RGB(154 / 255, 163 / 255, 181 / 255),
                tabTrack: RGB(1, 1, 1, 0.05),
                tabSelected: RGB(1, 1, 1, 0.13),
                rowHover: RGB(1, 1, 1, 0.04),
                rowSelected: RGB(1, 1, 1, 0.12),
                iconTileFill: RGB(1, 1, 1, 0.08),
                toastFill: RGB(0, 0, 0, 0.78),
                toastText: .hex(0xFFFFFF),
                modalScrim: RGB(0, 0, 0, 0.28),
                badgeLocal: RGB(232 / 255, 234 / 255, 239 / 255),
                badgeLocalSemantic: RGB(56 / 255, 189 / 255, 248 / 255),
                badgeAiSuggest: RGB(93 / 255, 206 / 255, 160 / 255),
                badgeAiCreate: RGB(196 / 255, 160 / 255, 255 / 255),
                badgeAiAutomation: RGB(110 / 255, 180 / 255, 220 / 255),
                badgeModel: RGB(232 / 255, 184 / 255, 109 / 255),
                badgeHistory: RGB(148 / 255, 163 / 255, 184 / 255),
                statusSuccess: .hex(0x30D158),
                statusFailure: .hex(0xFF453A),
                statusWarning: .hex(0xFF9F0A),
                statusRunning: .hex(0x0A84FF)
            )
        }
    }

    public static func badgeFill(_ badge: RGB, appearance: Appearance) -> RGB {
        let surface = spotlight(appearance).surface
        return RGB(badge.r, badge.g, badge.b, 0.16).composited(over: surface)
    }
}
