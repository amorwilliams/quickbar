import XCTest
@testable import QuickbarKit

final class SemVerTests: XCTestCase {
    func testOrdering() throws {
        XCTAssertTrue(try SemVer.parse("0.6.0") > SemVer.parse("0.5.0"))
        XCTAssertTrue(try SemVer.parse("0.10.0") > SemVer.parse("0.9.9"))
        XCTAssertEqual(try SemVer.parse("v0.6.0"), try SemVer.parse("0.6.0"))
        XCTAssertEqual(try SemVer.parse("0.6.0"), try SemVer.parse("0.6.0"))
        XCTAssertFalse(try SemVer.parse("0.5.0") > SemVer.parse("0.6.0"))
    }

    func testPrerelease() throws {
        XCTAssertTrue(try SemVer.parse("1.0.0") > SemVer.parse("1.0.0-alpha"))
        XCTAssertTrue(try SemVer.parse("1.0.0-alpha") < SemVer.parse("1.0.0-beta"))
    }

    func testInvalid() {
        XCTAssertThrowsError(try SemVer.parse(""))
        XCTAssertThrowsError(try SemVer.parse("1.2"))
        XCTAssertThrowsError(try SemVer.parse("abc"))
        XCTAssertThrowsError(try SemVer.parse("1.2.x"))
    }
}
