import XCTest
@testable import QuickbarKit

final class SettingsSearchLogicTests: XCTestCase {
    func testChineseQueryMatchesFullSubstring() {
        let timeout = SettingsSearchLogic.catalog.first { $0.id == "general.timeout" }!
        XCTAssertTrue(SettingsSearchLogic.matches(query: "超时", entry: timeout))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "透明度", entry: SettingsSearchLogic.catalog.first { $0.id == "general.opacity" }!))
        XCTAssertFalse(SettingsSearchLogic.matches(query: "透明度", entry: timeout))
        XCTAssertTrue(SettingsSearchLogic.tokenMatches("重排", haystack: "本地语义重排 rerank"))
        XCTAssertFalse(SettingsSearchLogic.tokenMatches("重排", haystack: "主题 外观"))
    }

    func testEnglishQueryIsCaseInsensitiveAndWordPrefix() {
        let timeout = SettingsSearchLogic.catalog.first { $0.id == "general.timeout" }!
        let opacity = SettingsSearchLogic.catalog.first { $0.id == "general.opacity" }!
        XCTAssertTrue(SettingsSearchLogic.matches(query: "timeout", entry: timeout))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "TIMEOUT", entry: timeout))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "time", entry: timeout))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "opacity", entry: opacity))
        XCTAssertTrue(SettingsSearchLogic.tokenMatches("time", haystack: "timeout automation"))
        XCTAssertFalse(SettingsSearchLogic.tokenMatches("out", haystack: "timeout"))
        XCTAssertFalse(SettingsSearchLogic.matches(query: "timeout", entry: opacity))
    }

    func testMultiWordQueryRequiresEveryToken() {
        let agentTimeout = SettingsSearchLogic.catalog.first { $0.id == "agents.form.timeout" }!
        let generalTimeout = SettingsSearchLogic.catalog.first { $0.id == "general.timeout" }!
        XCTAssertTrue(SettingsSearchLogic.matches(query: "模型 超时", entry: agentTimeout))
        XCTAssertFalse(SettingsSearchLogic.matches(query: "模型 超时", entry: generalTimeout))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "  模型   超时  ", entry: agentTimeout))
        XCTAssertFalse(SettingsSearchLogic.matches(query: "模型 timeout extra", entry: agentTimeout))
    }

    func testEmptyQueryDoesNotFilter() {
        XCTAssertTrue(SettingsSearchLogic.tokens(in: "").isEmpty)
        XCTAssertTrue(SettingsSearchLogic.tokens(in: "   ").isEmpty)
        XCTAssertTrue(SettingsSearchLogic.matches(query: "", haystack: "主题"))
        XCTAssertTrue(SettingsSearchLogic.matches(query: "  ", entry: SettingsSearchLogic.catalog[0]))
        let result = SettingsSearchLogic.search(query: "")
        XCTAssertTrue(result.isEmptyQuery)
        XCTAssertTrue(result.hits.isEmpty)
        XCTAssertEqual(SettingsSearchLogic.visibleTabs(query: ""), SettingsTabId.sidebarOrder)
        XCTAssertEqual(SettingsSearchLogic.visibleTabs(query: "   "), SettingsTabId.sidebarOrder)
    }

    func testTabFilterAndHitCounts() {
        let timeout = SettingsSearchLogic.search(query: "超时")
        XCTAssertTrue(timeout.tabHits.contains { $0.tab == .general && $0.count >= 1 })
        XCTAssertTrue(timeout.tabHits.contains { $0.tab == .agents && $0.count >= 1 })
        XCTAssertEqual(
            SettingsSearchLogic.visibleTabs(query: "超时"),
            timeout.tabHits.map(\.tab)
        )
        XCTAssertFalse(SettingsSearchLogic.visibleTabs(query: "超时").contains(.deps))

        let opacity = SettingsSearchLogic.search(query: "透明度")
        XCTAssertEqual(opacity.tabHits.map(\.tab), [.general])
        XCTAssertEqual(opacity.count(for: .general), 1)
        XCTAssertEqual(opacity.hits.map(\.title), ["Spotlight 透明度"])

        let english = SettingsSearchLogic.search(query: "timeout")
        XCTAssertTrue(english.count(for: .general) >= 1)
        XCTAssertTrue(english.hits.contains { $0.title == "单次运行超时" })
    }

    func testJumpToFirstHitTabWhenCurrentTabMisses() {
        XCTAssertEqual(
            SettingsSearchLogic.tabAfterSearch(current: .general, query: "超时"),
            .general
        )
        XCTAssertEqual(
            SettingsSearchLogic.tabAfterSearch(current: .deps, query: "超时"),
            .general
        )
        XCTAssertEqual(
            SettingsSearchLogic.tabAfterSearch(current: .maintain, query: "透明度"),
            .general
        )
        XCTAssertEqual(
            SettingsSearchLogic.tabAfterSearch(current: .tools, query: ""),
            .tools
        )
        XCTAssertEqual(
            SettingsSearchLogic.tabAfterSearch(current: .deps, query: "zzz"),
            .deps
        )
        XCTAssertEqual(SettingsSearchLogic.firstResultTab(query: "超时"), .general)
        XCTAssertNil(SettingsSearchLogic.firstResultTab(query: "zzz"))
    }

    func testEmptyResultCopyAndSuggestions() {
        XCTAssertEqual(
            SettingsSearchLogic.emptyMessage(query: "zzz"),
            "没有找到「zzz」相关的设置"
        )
        XCTAssertEqual(
            SettingsSearchLogic.emptyMessage(query: "  没有的词  "),
            "没有找到「没有的词」相关的设置"
        )
        let suggestions = SettingsSearchLogic.suggestedKeywords(query: "zzz")
        XCTAssertEqual(suggestions.count, 2)
        XCTAssertFalse(suggestions.contains { $0.lowercased() == "zzz" })
        XCTAssertTrue(SettingsSearchLogic.search(query: "zzz").hits.isEmpty)
        XCTAssertTrue(SettingsSearchLogic.visibleTabs(query: "zzz").isEmpty)
    }

    func testLiveRowsMergeKeywords() {
        let entries = SettingsSearchLogic.entries(
            tools: [(id: "weather", name: "天气", description: "查天气", keywords: ["forecast"])]
        )
        let hit = SettingsSearchLogic.search(query: "forecast", entries: entries)
        XCTAssertEqual(hit.hits.map(\.id), ["tools.item.weather"])
        XCTAssertEqual(hit.tabHits, [SettingsSearchTabHit(tab: .tools, count: 1)])
    }
}
