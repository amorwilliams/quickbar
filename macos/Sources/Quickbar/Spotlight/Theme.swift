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
