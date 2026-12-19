import XCTest
@testable import QuickbarKit

final class ToolManageTagsTests: XCTestCase {
    func tool(_ id: String, source: String, type: String, group: String?) -> ToolView {
        let groupJSON = group.map { "\"\($0)\"" } ?? "null"
        let json = """
        {"id":"\(id)","name":"\(id)","group":\(groupJSON),"type":"\(type)","actions":[],"models":[],
         "status":{"tool_id":"\(id)","kind":"unknown","label":""},
         "busy":false,"pinned":false,"usageScore":0,"permissions":[],
         "dangerousPermissions":false,"permissionsAcked":false,"source":"\(source)",
         "keywords":[],"aliases":[],"editable":true}
        """
        return try! JSONDecoder().decode(ToolView.self, from: Data(json.utf8))
    }

    func testLabelsAreDeduplicatedAndOrdered() {
        let labels = SettingsLogic.toolManageTags(tool("splash", source: "builtin", type: "builtin", group: "AI"))
        XCTAssertEqual(labels, ["builtin", "AI"])
    }

    func testEmptyGroupIsSkipped() {
        let labels = SettingsLogic.toolManageTags(tool("links", source: "home", type: "script", group: nil))
        XCTAssertEqual(labels, ["home", "script"])
    }
}
