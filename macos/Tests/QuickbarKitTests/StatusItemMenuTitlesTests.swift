import XCTest
@testable import QuickbarKit

final class StatusItemMenuTitlesTests: XCTestCase {
    func testMenuTitlesExcludeStartupDiagnostics() {
        let titles = MenuBarLayout.titles.compactMap { $0 }
        XCTAssertEqual(
            titles,
            ["打开 Quickbar", "设置", "检查更新…", "完全退出…", "退出"]
        )
        XCTAssertFalse(titles.contains(where: { $0.contains("可移除卷") }))
        XCTAssertFalse(titles.contains(where: { $0.contains("重试启动") }))
    }
}
