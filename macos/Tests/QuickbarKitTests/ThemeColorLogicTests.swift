import XCTest
@testable import QuickbarKit

final class ThemeColorLogicTests: XCTestCase {
    func testLightSettingsSurfacesAreBright() {
        let light = ThemeColorLogic.settings(.light)
        XCTAssertGreaterThanOrEqual(light.sidebarBackground.averageLuma, 0.88)
        XCTAssertGreaterThanOrEqual(light.contentBackground.averageLuma, 0.88)
        XCTAssertGreaterThanOrEqual(light.windowBackground.averageLuma, 0.88)
        XCTAssertGreaterThanOrEqual(light.cardFill.averageLuma, 0.88)
    }

    func testDarkSettingsSurfacesStayDark() {
        let dark = ThemeColorLogic.settings(.dark)
        XCTAssertLessThan(dark.windowBackground.averageLuma, 0.20)
        XCTAssertLessThan(dark.sidebarBackground.averageLuma, 0.22)
        XCTAssertEqual(dark.windowBackground.r, 0.10, accuracy: 0.0001)
        XCTAssertEqual(dark.windowBackground.g, 0.10, accuracy: 0.0001)
        XCTAssertEqual(dark.windowBackground.b, 0.11, accuracy: 0.0001)
    }

    func testLightSettingsTextContrast() {
        let light = ThemeColorLogic.settings(.light)
        let surfaces = [light.windowBackground, light.sidebarBackground, light.contentBackground, light.cardFill]
        for surface in surfaces {
            XCTAssertGreaterThanOrEqual(light.bodyText.contrastRatio(against: surface), 4.5)
            XCTAssertGreaterThanOrEqual(light.secondaryText.contrastRatio(against: surface), 3.0)
        }
    }

    func testDarkSettingsTextContrast() {
        let dark = ThemeColorLogic.settings(.dark)
        XCTAssertGreaterThanOrEqual(dark.bodyText.contrastRatio(against: dark.windowBackground), 4.5)
        XCTAssertGreaterThanOrEqual(dark.secondaryText.contrastRatio(against: dark.windowBackground), 3.0)
    }

    func testLightSpotlightBadgeAndMutedContrast() {
        let light = ThemeColorLogic.spotlight(.light)
        XCTAssertGreaterThanOrEqual(light.text.contrastRatio(against: light.surface), 4.5)
        XCTAssertGreaterThanOrEqual(light.muted.contrastRatio(against: light.surface), 3.0)
        let badges = [
            light.badgeLocal, light.badgeLocalSemantic, light.badgeAiSuggest,
            light.badgeAiCreate, light.badgeAiAutomation, light.badgeModel, light.badgeHistory,
        ]
        for badge in badges {
            let fill = ThemeColorLogic.badgeFill(badge, appearance: .light)
            XCTAssertGreaterThanOrEqual(badge.contrastRatio(against: fill), 3.0, "badge \(badge)")
            XCTAssertGreaterThanOrEqual(badge.contrastRatio(against: light.surface), 3.0)
        }
        XCTAssertGreaterThanOrEqual(light.toastText.contrastRatio(against: light.toastFill.composited(over: light.surface)), 4.5)
    }

    func testDarkSpotlightTokensUnchanged() {
        let dark = ThemeColorLogic.spotlight(.dark)
        XCTAssertEqual(dark.badgeAiCreate.r, 196 / 255, accuracy: 0.0001)
        XCTAssertEqual(dark.badgeAiCreate.g, 160 / 255, accuracy: 0.0001)
        XCTAssertEqual(dark.badgeAiCreate.b, 1, accuracy: 0.0001)
        XCTAssertEqual(dark.badgeModel.r, 232 / 255, accuracy: 0.0001)
        XCTAssertEqual(dark.surface.r, 30 / 255, accuracy: 0.0001)
        XCTAssertEqual(dark.text.r, 232 / 255, accuracy: 0.0001)
        XCTAssertGreaterThanOrEqual(dark.text.contrastRatio(against: dark.surface), 4.5)
        XCTAssertGreaterThanOrEqual(dark.muted.contrastRatio(against: dark.surface), 3.0)
    }

    func testStatusColorsStayReadableInBothAppearances() {
        for appearance in [ThemeColorLogic.Appearance.light, .dark] {
            let settings = ThemeColorLogic.settings(appearance)
            let spotlight = ThemeColorLogic.spotlight(appearance)
            let settingsSurface = settings.cardFill
            let spotlightSurface = spotlight.surface
            for color in [settings.statusSuccess, settings.statusFailure, settings.statusWarning, settings.statusRunning] {
                XCTAssertGreaterThanOrEqual(color.contrastRatio(against: settingsSurface), 3.0)
            }
            for color in [spotlight.statusSuccess, spotlight.statusFailure, spotlight.statusWarning, spotlight.statusRunning] {
                XCTAssertGreaterThanOrEqual(color.contrastRatio(against: spotlightSurface), 3.0)
            }
        }
    }
}
