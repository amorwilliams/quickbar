import XCTest
@testable import QuickbarKit

final class SpotlightLayoutTests: XCTestCase {
    func testCollapsedHidesTabsAndBody() {
        let chrome = SpotlightLayout.chromeMode(tabIsTools: true, toolsMode: "collapsed")
        XCTAssertEqual(chrome, .collapsed)
        XCTAssertFalse(SpotlightLayout.showsTabs(chrome))
        XCTAssertFalse(SpotlightLayout.showsBody(chrome))
        XCTAssertEqual(
            SpotlightLayout.topChromeHeight(for: chrome),
            SpotlightGeometry.collapsedHeight,
            accuracy: 0.5
        )
    }

    func testResultsShowsBodyWithoutTabs() {
        let chrome = SpotlightLayout.chromeMode(tabIsTools: true, toolsMode: "results")
        XCTAssertEqual(chrome, .results)
        XCTAssertFalse(SpotlightLayout.showsTabs(chrome))
        XCTAssertTrue(SpotlightLayout.showsBody(chrome))
    }

    func testFullModeShowsTabs() {
        let toolsFull = SpotlightLayout.chromeMode(tabIsTools: true, toolsMode: "full")
        XCTAssertEqual(toolsFull, .full)
        XCTAssertTrue(SpotlightLayout.showsTabs(toolsFull))

        let create = SpotlightLayout.chromeMode(tabIsTools: false, toolsMode: "collapsed")
        XCTAssertEqual(create, .full)
        XCTAssertTrue(SpotlightLayout.showsTabs(create))
    }

    func testContentFramesCollapsedCapsuleInset() {
        let bounds = CGRect(x: 0, y: 0, width: 680, height: 72)
        let frames = SpotlightLayout.contentFrames(in: bounds, chrome: .collapsed)
        XCTAssertEqual(frames.capsule.minX, SpotlightLayout.windowInset, accuracy: 0.1)
        XCTAssertEqual(frames.capsule.width, 680 - SpotlightLayout.windowInset * 2, accuracy: 0.1)
        XCTAssertEqual(frames.capsule.height, SpotlightLayout.capsuleHeight, accuracy: 0.1)
        XCTAssertEqual(frames.capsule.maxY, bounds.maxY - SpotlightLayout.windowInset, accuracy: 0.1)
        XCTAssertEqual(frames.body.height, 0, accuracy: 0.1)
        XCTAssertEqual(frames.tabs.height, 0, accuracy: 0.1)
    }

    func testContentFramesResultsBodyPaddingGap() {
        let bounds = CGRect(x: 0, y: 0, width: 680, height: 320)
        let frames = SpotlightLayout.contentFrames(in: bounds, chrome: .results)
        XCTAssertGreaterThan(frames.body.height, 0)
        XCTAssertEqual(frames.tabs.height, 0, accuracy: 0.1)
        // Shared glass surface covers the whole expanded panel.
        XCTAssertEqual(frames.surface.minY, bounds.minY + SpotlightLayout.windowInset, accuracy: 0.1)
        XCTAssertEqual(frames.surface.maxY, bounds.maxY - SpotlightLayout.windowInset, accuracy: 0.1)
        XCTAssertEqual(frames.capsule.minY - frames.divider.maxY, SpotlightLayout.dividerTopGap, accuracy: 0.5)
        XCTAssertEqual(frames.divider.height, SpotlightLayout.dividerHeight, accuracy: 0.1)
        XCTAssertEqual(frames.body.maxY, frames.divider.minY, accuracy: 0.1)
        XCTAssertEqual(frames.body.minY, SpotlightLayout.windowInset, accuracy: 0.1)
    }

    func testContentFramesFullIncludesTabBarInsideBody() {
        let bounds = CGRect(x: 0, y: 0, width: 680, height: 420)
        let frames = SpotlightLayout.contentFrames(in: bounds, chrome: .full)
        XCTAssertEqual(frames.tabs.height, SpotlightLayout.tabBarHeight, accuracy: 0.1)
        XCTAssertEqual(frames.capsule.height, SpotlightLayout.capsuleHeight, accuracy: 0.1)
        XCTAssertGreaterThan(frames.body.height, 0)
        // Tabs are body-local: top of body content area.
        XCTAssertEqual(
            frames.tabs.maxY,
            frames.body.height - SpotlightLayout.bodyPadding,
            accuracy: 0.5
        )
        let content = SpotlightLayout.bodyContentFrame(bodyBounds: CGRect(origin: .zero, size: frames.body.size), chrome: .full)
        XCTAssertGreaterThan(content.height, 0)
        XCTAssertEqual(content.maxY, frames.tabs.minY - SpotlightLayout.tabBarGap, accuracy: 0.5)
    }


    func testShortPanelKeepsContentClearOfTabs() {
        // Regression: a short panel let the results view grow over the tab band,
        // so clicking 工具/聊天/自动化 hit the results view instead of the tab.
        let heights: [CGFloat] = [120, 160, 200, 240, 420]
        for height in heights {
            let bounds = CGRect(x: 0, y: 0, width: 680, height: height)
            for chrome in [SpotlightLayout.ChromeMode.results, .full] {
                let frames = SpotlightLayout.contentFrames(in: bounds, chrome: chrome)
                let bodyBounds = CGRect(origin: .zero, size: frames.body.size)
                let content = SpotlightLayout.bodyContentFrame(bodyBounds: bodyBounds, chrome: chrome)
                guard frames.tabs.height > 0 else { continue }
                XCTAssertLessThanOrEqual(
                    content.maxY,
                    frames.tabs.minY + 0.5,
                    "content overlaps the tab band at height \(height) (\(chrome))"
                )
            }
        }
    }

    func testCapsuleGeometryStableAcrossChromeModes() {
        let bounds = CGRect(x: 0, y: 0, width: 680, height: 420)
        let modes: [SpotlightLayout.ChromeMode] = [.collapsed, .results, .full]
        let layouts = modes.map { SpotlightLayout.paneLayout(bounds: bounds, chrome: $0) }
        let topOffset = bounds.maxY - layouts[0].capsule.maxY
        let capsuleHeight = layouts[0].capsule.height
        let fieldTop = layouts[0].capsule.maxY - layouts[0].searchField.maxY
        for layout in layouts {
            XCTAssertEqual(bounds.maxY - layout.capsule.maxY, topOffset, accuracy: 0.1)
            XCTAssertEqual(layout.capsule.height, capsuleHeight, accuracy: 0.1)
            XCTAssertEqual(layout.capsule.height, SpotlightLayout.capsuleHeight, accuracy: 0.1)
            XCTAssertEqual(
                layout.capsule.maxY - layout.searchField.maxY,
                fieldTop,
                accuracy: 0.1
            )
        }
    }

    func testSearchFieldFramesHaveHorizontalPadding() {
        let capsule = CGRect(x: 8, y: 10, width: 664, height: 52)
        let frames = SpotlightLayout.searchFieldFrames(in: capsule)
        XCTAssertEqual(frames.icon.minX, capsule.minX + SpotlightLayout.capsuleHorizontalPadding, accuracy: 0.1)
        XCTAssertEqual(
            frames.field.maxX,
            capsule.maxX - SpotlightLayout.capsuleHorizontalPadding,
            accuracy: 0.1
        )
        XCTAssertEqual(frames.field.midY, capsule.midY, accuracy: 0.1)
    }

    func testToolsHeightCollapsedAndExpanded() {
        XCTAssertEqual(
            SpotlightHeight.toolsHeight(mode: "collapsed", rowCount: 0, visibleHeight: 900),
            SpotlightGeometry.collapsedHeight
        )
        let results = SpotlightHeight.toolsHeight(mode: "results", rowCount: 3, visibleHeight: 900)
        XCTAssertGreaterThan(results, SpotlightGeometry.collapsedHeight)
        let full = SpotlightHeight.toolsHeight(mode: "full", rowCount: 3, visibleHeight: 900)
        XCTAssertGreaterThan(full, results - 1)
    }

    func testBadgeLabelTokens() {
        XCTAssertEqual(ResultBadge.local.label, "本地")
        XCTAssertEqual(ResultBadge.localSemantic.label, "本地语义")
        XCTAssertEqual(ResultBadge.aiSuggest.label, "AI 建议")
        XCTAssertEqual(ResultBadge.aiCreate.label, "AI 新建")
        XCTAssertEqual(ResultBadge.model.label, "模型")
        XCTAssertEqual(ResultBadge.history.label, "历史")
    }

    func testListRowGridSharesTextLeadingEdge() {
        let toolText = SpotlightLayout.listTextLeadingInset(hasChevron: true, hasIcon: true)
        let actionText = SpotlightLayout.listTextLeadingInset(hasChevron: true, hasIcon: true)
        let automationText = SpotlightLayout.listTextLeadingInset(hasChevron: false, hasIcon: true)
        let chatText = SpotlightLayout.listRowHorizontalPadding
        XCTAssertEqual(toolText, actionText, accuracy: 0.1)
        XCTAssertEqual(
            toolText,
            SpotlightLayout.listRowHorizontalPadding
                + SpotlightLayout.listChevronColumnWidth
                + SpotlightLayout.listChevronSpacing
                + SpotlightLayout.listIconColumnWidth
                + SpotlightLayout.listIconSpacing,
            accuracy: 0.1
        )
        XCTAssertEqual(
            automationText,
            SpotlightLayout.listRowHorizontalPadding
                + SpotlightLayout.listIconColumnWidth
                + SpotlightLayout.listIconSpacing,
            accuracy: 0.1
        )
        XCTAssertEqual(SpotlightLayout.listIconColumnWidth, 28, accuracy: 0.1)
        XCTAssertEqual(SpotlightLayout.listTextStackSpacing, 2, accuracy: 0.1)
        XCTAssertEqual(SpotlightLayout.listTrailingPadding, 16, accuracy: 0.1)
        XCTAssertEqual(chatText, SpotlightLayout.listRowHorizontalPadding, accuracy: 0.1)
        XCTAssertLessThan(automationText, toolText)
        XCTAssertEqual(
            SpotlightLayout.listGroupLabelLeadingInset(),
            SpotlightLayout.listRowHorizontalPadding + SpotlightLayout.listChevronColumnWidth + 6,
            accuracy: 0.1
        )
    }

    func testLayoutTokenRanges() {
        // Capsule is a full pill: corner radius equals half the capsule height.
        XCTAssertEqual(
            SpotlightLayout.capsuleCornerRadius,
            SpotlightLayout.capsuleHeight / 2,
            accuracy: 0.1
        )
        XCTAssertEqual(SpotlightLayout.bodyCornerRadius, SpotlightLayout.expandedCornerRadius, accuracy: 0.1)
        XCTAssertGreaterThanOrEqual(SpotlightLayout.expandedCornerRadius, 22)
        XCTAssertLessThanOrEqual(SpotlightLayout.expandedCornerRadius, 26)
        XCTAssertGreaterThanOrEqual(SpotlightLayout.bodyPadding, 8)
        XCTAssertLessThanOrEqual(SpotlightLayout.bodyPadding, 10)
        XCTAssertEqual(SpotlightLayout.windowInset, 8, accuracy: 0.1)
        XCTAssertEqual(SpotlightLayout.tabFontSize, 13, accuracy: 0.1)
    }

    func testSpotlightRowHeightsMatchAppleStyle() {
        XCTAssertEqual(SpotlightHeight.rowHeight, 60, accuracy: 0.1)
        XCTAssertEqual(SpotlightHeight.groupHeaderHeight, 30, accuracy: 0.1)
        XCTAssertEqual(SpotlightHeight.toolHeaderHeight, 48, accuracy: 0.1)
        XCTAssertEqual(SpotlightHeight.emptyHeight, 104, accuracy: 0.1)
        XCTAssertGreaterThanOrEqual(SpotlightHeight.listVerticalPadding, 2)
        XCTAssertLessThanOrEqual(SpotlightHeight.listVerticalPadding, 6)
    }

    func testListContentHeightSumsRowKinds() {
        let match = ActionMatch(
            toolId: "t1",
            toolName: "Test",
            actionId: "open",
            label: "Open",
            key: "open",
            kind: .action,
            score: 1,
            source: .local
        )
        let rows: [SpotlightRowKind] = [
            .groupHeader(name: "链接", collapsed: false, count: 1),
            .action(match: match),
            .empty(message: "无匹配", showCreate: true),
        ]
        let expected =
            SpotlightHeight.groupHeaderHeight
            + SpotlightHeight.rowHeight
            + SpotlightHeight.emptyHeight
            + SpotlightHeight.listVerticalPadding * 2
        XCTAssertEqual(SpotlightHeight.listContentHeight(rows: rows), expected, accuracy: 0.1)
        XCTAssertEqual(
            SpotlightHeight.rowHeight(for: .groupHeader(name: "x", collapsed: true, count: 0)),
            SpotlightHeight.groupHeaderHeight,
            accuracy: 0.1
        )
        XCTAssertEqual(
            SpotlightHeight.rowHeight(for: .action(match: match)),
            SpotlightHeight.rowHeight,
            accuracy: 0.1
        )
    }

    func testToolsHeightUsesListContent() {
        let list = SpotlightHeight.listContentHeight(rows: [
            .action(match: ActionMatch(
                toolId: "t",
                toolName: "T",
                actionId: "a",
                label: "A",
                key: "a",
                kind: .action,
                score: 1,
                source: .local
            )),
            .action(match: ActionMatch(
                toolId: "t",
                toolName: "T",
                actionId: "b",
                label: "B",
                key: "b",
                kind: .action,
                score: 1,
                source: .aiSuggest
            )),
        ])
        let h = SpotlightHeight.toolsHeight(
            mode: "results",
            listContentHeight: list,
            visibleHeight: 900
        )
        XCTAssertGreaterThan(h, SpotlightGeometry.collapsedHeight)
        XCTAssertEqual(
            ResultBadge.from(source: .aiSuggest, kind: .action).label,
            "AI 建议"
        )
        XCTAssertEqual(ResultBadge.local.label, "本地")
        XCTAssertEqual(ResultBadge.history.label, "历史")
    }
}
