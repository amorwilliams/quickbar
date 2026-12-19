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

    func testIconVerticalAlignmentCentersInFullContent() {
        let plain = SettingsLayoutLogic.RowContent(
            hasIcon: true, hasTags: false, hasSubtitle: false, hasTrailing: true
        )
        let tagged = SettingsLayoutLogic.RowContent(
            hasIcon: true, hasTags: true, hasSubtitle: false, hasTrailing: true
        )
        let full = SettingsLayoutLogic.RowContent(
            hasIcon: true, hasTags: true, hasSubtitle: true, hasTrailing: true
        )
        for content in [plain, tagged, full] {
            let metrics = SettingsLayoutLogic.rowMetrics(content)
            XCTAssertEqual(metrics.iconVerticalAlignment, .centerInContent)
            XCTAssertEqual(
                SettingsLayoutLogic.iconVerticalAlignment(for: content),
                .centerInContent
            )
            // Center alignment uses HStack.center → no top padding.
            XCTAssertEqual(metrics.iconContentCenterOffset, 0)
            XCTAssertEqual(metrics.iconTitleCenterOffset, 0)
            let stack = SettingsLayoutLogic.textStackHeight(
                hasTags: content.hasTags,
                hasSubtitle: content.hasSubtitle
            )
            XCTAssertEqual(metrics.iconCenterYInContent, stack / 2, accuracy: 0.01)
            XCTAssertEqual(
                SettingsLayoutLogic.iconCenterYInContent(
                    hasTags: content.hasTags,
                    hasSubtitle: content.hasSubtitle
                ),
                stack / 2,
                accuracy: 0.01
            )
            XCTAssertGreaterThanOrEqual(metrics.minHeight, stack)
        }
        // Multi-line stacks are taller; icon center Y moves down with the stack.
        let plainY = SettingsLayoutLogic.iconCenterYInContent(hasTags: false, hasSubtitle: false)
        let taggedY = SettingsLayoutLogic.iconCenterYInContent(hasTags: true, hasSubtitle: false)
        let fullY = SettingsLayoutLogic.iconCenterYInContent(hasTags: true, hasSubtitle: true)
        XCTAssertEqual(plainY, SettingsLayoutLogic.titleLineHeight / 2, accuracy: 0.01)
        XCTAssertGreaterThan(taggedY, plainY)
        XCTAssertGreaterThan(fullY, taggedY)
        let noIcon = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: false, hasTags: false, hasSubtitle: false, hasTrailing: true)
        )
        XCTAssertEqual(noIcon.iconColumnWidth, 0)
        XCTAssertEqual(noIcon.iconSpacing, 0)
        XCTAssertEqual(noIcon.iconContentCenterOffset, 0)
        XCTAssertEqual(noIcon.iconCenterYInContent, 0)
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

    func testTrailingKindReservesPickerAndButtonClusters() {
        let usable = SettingsLayoutLogic.usableContentWidth(windowWidth: 820)
        let picker = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .picker),
            usableWidth: usable
        )
        let narrow = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .pickerNarrow),
            usableWidth: usable
        )
        let buttons = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, hasTags: true, trailingKind: .buttonCluster)
        )
        let wideButtons = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .buttonClusterWide)
        )
        let control = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .control)
        )
        XCTAssertEqual(
            picker.trailingColumnWidth,
            SettingsLayoutLogic.trailingPickerWidth(usableWidth: usable)
        )
        XCTAssertEqual(
            narrow.trailingColumnWidth,
            SettingsLayoutLogic.trailingPickerNarrowWidth(usableWidth: usable)
        )
        XCTAssertEqual(buttons.trailingColumnWidth, SettingsLayoutLogic.trailingButtonClusterWidth)
        XCTAssertEqual(
            wideButtons.trailingColumnWidth,
            SettingsLayoutLogic.trailingButtonClusterWideWidth
        )
        XCTAssertEqual(control.trailingColumnWidth, SettingsLayoutLogic.trailingControlMinWidth)
        XCTAssertGreaterThan(picker.trailingColumnWidth, control.trailingColumnWidth)
        XCTAssertEqual(picker.textLeadingInset, control.textLeadingInset)
        XCTAssertEqual(
            SettingsLayoutLogic.sectionTitleHorizontalPadding,
            SettingsLayoutLogic.rowHorizontalPadding
        )
    }

    func testFormLabelWidthIsUniform() {
        XCTAssertEqual(SettingsLayoutLogic.formLabelWidth, 80)
        XCTAssertEqual(
            SettingsLayoutLogic.formControlLeadingInset(),
            80 + SettingsLayoutLogic.formLabelSpacing
        )
        XCTAssertEqual(
            SettingsLayoutLogic.trailingColumnWidth(.custom(200)),
            200
        )
        XCTAssertEqual(SettingsLayoutLogic.trailingColumnWidth(.none), 0)
        // Expanded forms must not dual-column labeled fields (breaks 推理强度 grid).
        XCTAssertTrue(SettingsLayoutLogic.formUsesSingleColumnGrid)
        XCTAssertTrue(SettingsLayoutLogic.formStacksLabeledFields(windowColumns: .one))
        XCTAssertTrue(SettingsLayoutLogic.formStacksLabeledFields(windowColumns: .two))
    }

    func testClampedTrailingKeepsMinTextColumn() {
        let tightUsable: CGFloat = 280
        let requested = SettingsLayoutLogic.preferredTrailingPickerWidth
        let clamped = SettingsLayoutLogic.clampedTrailingColumnWidth(
            requested: requested,
            hasIcon: true,
            usableWidth: tightUsable,
            minTextColumnWidth: 96
        )
        XCTAssertLessThan(clamped, requested)
        XCTAssertGreaterThanOrEqual(clamped, SettingsLayoutLogic.trailingControlMinWidth)
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .picker),
            usableWidth: tightUsable
        )
        XCTAssertEqual(metrics.trailingColumnWidth, clamped)
        // Wide windows keep the full preferred picker width.
        let wide = SettingsLayoutLogic.usableContentWidth(windowWidth: 1200)
        let wideMetrics = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: true, trailingKind: .picker),
            usableWidth: wide
        )
        XCTAssertEqual(
            wideMetrics.trailingColumnWidth,
            SettingsLayoutLogic.trailingPickerWidth(usableWidth: wide)
        )
    }

    func testPickerPairReservesModelEffortAndSpacing() {
        XCTAssertEqual(SettingsLayoutLogic.pairPickerSpacing, 6)
        XCTAssertEqual(SettingsLayoutLogic.effortPickerSlotWidth, 96)
        for window: CGFloat in [820, 1200] {
            let usable = SettingsLayoutLogic.usableContentWidth(windowWidth: window)
            let pair = SettingsLayoutLogic.trailingColumnWidth(.pickerPair, usableWidth: usable)
            let expected =
                SettingsLayoutLogic.trailingPickerWidth(usableWidth: usable)
                + SettingsLayoutLogic.pairPickerSpacing
                + SettingsLayoutLogic.trailingPickerNarrowWidth(usableWidth: usable)
            XCTAssertEqual(pair, expected)
            XCTAssertEqual(SettingsLayoutLogic.sharedTrailingRailWidth(usableWidth: usable), pair)
            let metrics = SettingsLayoutLogic.rowMetrics(
                .init(hasIcon: true, trailingKind: .pickerPair),
                usableWidth: usable
            )
            XCTAssertEqual(
                metrics.trailingColumnWidth,
                SettingsLayoutLogic.clampedTrailingColumnWidth(
                    requested: pair,
                    hasIcon: true,
                    usableWidth: usable
                )
            )
            XCTAssertGreaterThan(metrics.trailingColumnWidth, SettingsLayoutLogic.trailingPickerWidth(usableWidth: usable))
        }
    }
}
