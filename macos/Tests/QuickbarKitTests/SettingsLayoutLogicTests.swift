import XCTest
@testable import QuickbarKit

final class SettingsLayoutLogicTests: XCTestCase {
    func testWindowMinimumMatchesGeometryStore() {
        XCTAssertEqual(SettingsLayoutLogic.windowMinWidth, 820)
        XCTAssertEqual(SettingsLayoutLogic.windowMinHeight, 560)
        XCTAssertEqual(WindowGeometryStore.minWidth, Double(SettingsLayoutLogic.windowMinWidth))
        XCTAssertEqual(WindowGeometryStore.minHeight, Double(SettingsLayoutLogic.windowMinHeight))
    }

    func testNarrowWindowIsSingleColumnAndTruncates() {
        // Preferred minimum window: single column, titles truncate when tight.
        let strategy = SettingsLayoutLogic.strategy(windowWidth: SettingsLayoutLogic.windowMinWidth)
        XCTAssertEqual(strategy.columns, .one)
        XCTAssertTrue(strategy.truncateTitles)
        XCTAssertLessThan(strategy.contentWidth, SettingsLayoutLogic.dualColumnMinUsableWidth)
        XCTAssertLessThanOrEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.minTrailingPickerWidth)
    }

    func testMediumWindowUsesTwoColumnsWithoutTruncation() {
        let strategy = SettingsLayoutLogic.strategy(windowWidth: 1100)
        XCTAssertEqual(strategy.columns, .two)
        XCTAssertFalse(strategy.truncateTitles)
        XCTAssertEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(strategy.contentWidth, SettingsLayoutLogic.dualColumnMinUsableWidth)
    }

    func testWideWindowCapsContentWidth() {
        let strategy = SettingsLayoutLogic.strategy(windowWidth: 1600)
        XCTAssertEqual(strategy.columns, .two)
        XCTAssertEqual(strategy.contentWidth, SettingsLayoutLogic.contentMaxWidth)
        XCTAssertEqual(strategy.trailingPickerWidth, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertEqual(strategy.sliderWidth, SettingsLayoutLogic.preferredSliderWidth)
        XCTAssertFalse(strategy.truncateTitles)
    }

    func testContentAreaExcludesFixedSidebar() {
        let window: CGFloat = 920
        let area = SettingsLayoutLogic.contentAreaWidth(windowWidth: window)
        XCTAssertEqual(
            area,
            window - SettingsLayoutLogic.sidebarWidth - SettingsLayoutLogic.sidebarDividerWidth
        )
    }

    func testUsableWidthAccountsForPaddingAndGutter() {
        let window: CGFloat = 920
        let area = SettingsLayoutLogic.contentAreaWidth(windowWidth: window)
        let usable = SettingsLayoutLogic.usableContentWidth(windowWidth: window)
        let expected = min(
            area - SettingsLayoutLogic.contentPadding - (SettingsLayoutLogic.contentPadding + SettingsLayoutLogic.scrollGutter),
            SettingsLayoutLogic.contentMaxWidth
        )
        XCTAssertEqual(usable, expected)
    }

    func testFormColumnThreshold() {
        XCTAssertEqual(SettingsLayoutLogic.formColumnCount(usableWidth: 559), .one)
        XCTAssertEqual(SettingsLayoutLogic.formColumnCount(usableWidth: 560), .two)
    }

    func testPickerWidthShrinksOnTightContent() {
        let tight = SettingsLayoutLogic.trailingPickerWidth(usableWidth: 280)
        XCTAssertLessThan(tight, SettingsLayoutLogic.preferredTrailingPickerWidth)
        XCTAssertGreaterThanOrEqual(tight, SettingsLayoutLogic.minTrailingPickerWidth)
    }

    // MARK: - Row alignment grid

    func testTextLeadingInsetMatchesIconGrid() {
        let withIcon = SettingsLayoutLogic.textLeadingInset(hasIcon: true)
        XCTAssertEqual(
            withIcon,
            SettingsLayoutLogic.rowHorizontalPadding
                + SettingsLayoutLogic.iconColumnWidth
                + SettingsLayoutLogic.iconSpacing
        )
        XCTAssertEqual(
            SettingsLayoutLogic.textLeadingInset(hasIcon: false),
            SettingsLayoutLogic.rowHorizontalPadding
        )
        XCTAssertEqual(
            SettingsLayoutLogic.dividerLeadingInset(hasIcon: true),
            withIcon
        )
    }

    func testTitleTagsSubtitleShareOneLeadingEdge() {
        let base = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: false, hasSubtitle: false, hasTrailing: true)
        )
        let withTags = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: false, hasTrailing: true)
        )
        let withSubtitle = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: false, hasSubtitle: true, hasTrailing: true)
        )
        let full = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true, hasTrailingMore: true)
        )
        XCTAssertEqual(base.textLeadingInset, withTags.textLeadingInset)
        XCTAssertEqual(base.textLeadingInset, withSubtitle.textLeadingInset)
        XCTAssertEqual(base.textLeadingInset, full.textLeadingInset)
        XCTAssertEqual(base.textStackSpacing, SettingsLayoutLogic.textStackSpacing)
        XCTAssertEqual(withTags.textStackSpacing, base.textStackSpacing)
        XCTAssertEqual(full.dividerLeadingInset, full.textLeadingInset)
    }

    func testRowMinHeightGrowsWithTagsAndSubtitle() {
        let plain = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: false, hasSubtitle: false, hasTrailing: true)
        )
        let tagged = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: false, hasTrailing: true)
        )
        let full = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true)
        )
        XCTAssertTrue(plain.isSingleLine)
        XCTAssertFalse(tagged.isSingleLine)
        XCTAssertFalse(full.isSingleLine)
        XCTAssertEqual(plain.minHeight, SettingsLayoutLogic.rowMinHeight)
        XCTAssertGreaterThan(tagged.minHeight, plain.minHeight)
        XCTAssertGreaterThan(full.minHeight, tagged.minHeight)
        XCTAssertEqual(
            SettingsLayoutLogic.textStackHeight(hasTags: true, hasSubtitle: true),
            SettingsLayoutLogic.titleLineHeight
                + SettingsLayoutLogic.textStackSpacing
                + SettingsLayoutLogic.tagRowHeight
                + SettingsLayoutLogic.textStackSpacing
                + SettingsLayoutLogic.subtitleLineHeight
        )
    }

    func testTrailingColumnReservesSwitchAndMore() {
        let switchOnly = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true, hasTrailingMore: false)
        )
        let withMore = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true, hasTrailingMore: true)
        )
        let noTrailing = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: false, hasTrailing: false)
        )
        XCTAssertEqual(switchOnly.trailingColumnWidth, SettingsLayoutLogic.trailingControlMinWidth)
        XCTAssertEqual(
            withMore.trailingColumnWidth,
            SettingsLayoutLogic.trailingControlMinWidth
                + SettingsLayoutLogic.trailingControlSpacing
                + SettingsLayoutLogic.trailingMoreButtonWidth
        )
        XCTAssertEqual(noTrailing.trailingColumnWidth, 0)
        XCTAssertGreaterThan(withMore.trailingColumnWidth, switchOnly.trailingColumnWidth)
    }

    func testIconTitleCenterOffsetCentersIconOnTitleBand() {
        let offset = SettingsLayoutLogic.iconTitleCenterOffset()
        XCTAssertEqual(
            offset,
            (SettingsLayoutLogic.titleLineHeight - SettingsLayoutLogic.iconColumnWidth) / 2
        )
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true)
        )
        XCTAssertEqual(metrics.iconTitleCenterOffset, offset)
        let noIcon = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: false, hasTags: false, hasSubtitle: false, hasTrailing: true)
        )
        XCTAssertEqual(noIcon.iconColumnWidth, 0)
        XCTAssertEqual(noIcon.iconSpacing, 0)
        XCTAssertEqual(noIcon.iconTitleCenterOffset, 0)
    }

    func testFormLabelGridIsTrailingAligned() {
        XCTAssertEqual(SettingsLayoutLogic.formLabelAlignment, .trailing)
        XCTAssertEqual(SettingsLayoutLogic.formLabelWidth, SettingsLogic.formLabelWidth)
        XCTAssertEqual(
            SettingsLayoutLogic.formControlLeadingInset(),
            SettingsLayoutLogic.formLabelWidth + SettingsLayoutLogic.formLabelSpacing
        )
    }

    func testTrailingFitsAtNarrowAndWideWindows() {
        let narrow = SettingsLayoutLogic.usableContentWidth(windowWidth: SettingsLayoutLogic.windowMinWidth)
        let wide = SettingsLayoutLogic.usableContentWidth(windowWidth: 1200)
        let content = SettingsLayoutLogic.RowContent(
            hasIcon: true,
            hasTags: true,
            hasSubtitle: true,
            hasTrailing: true,
            hasTrailingMore: true
        )
        let narrowPicker = SettingsLayoutLogic.trailingPickerWidth(usableWidth: narrow)
        let widePicker = SettingsLayoutLogic.trailingPickerWidth(usableWidth: wide)
        XCTAssertTrue(
            SettingsLayoutLogic.trailingFits(
                usableWidth: narrow,
                pickerWidth: narrowPicker,
                content: content
            )
        )
        XCTAssertTrue(
            SettingsLayoutLogic.trailingFits(
                usableWidth: wide,
                pickerWidth: widePicker,
                content: content
            )
        )
        XCTAssertFalse(
            SettingsLayoutLogic.trailingFits(
                usableWidth: 200,
                pickerWidth: 180,
                content: content,
                minTextColumnWidth: 120
            )
        )
    }

    func testShortcutRowWithoutIconUsesPaddingLeading() {
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: false, hasTags: false, hasSubtitle: false, hasTrailing: true)
        )
        XCTAssertEqual(metrics.textLeadingInset, SettingsLayoutLogic.rowHorizontalPadding)
        XCTAssertEqual(metrics.dividerLeadingInset, SettingsLayoutLogic.rowHorizontalPadding)
        XCTAssertTrue(metrics.isSingleLine)
    }
}
