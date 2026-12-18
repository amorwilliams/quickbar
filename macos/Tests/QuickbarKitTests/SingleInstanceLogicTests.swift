import XCTest
@testable import QuickbarKit

final class SingleInstanceLogicTests: XCTestCase {
    private let prodExec = "/Users/robin/Work/quickbar/build/macos/Quickbar.app/Contents/MacOS/Quickbar"

    func testSameBundleIdDefers() {
        let existing = SingleInstanceLogic.Candidate(
            pid: 42,
            bundleId: "com.quickbar.desktop",
            executablePath: "/Applications/Quickbar.app/Contents/MacOS/Quickbar"
        )
        let winner = SingleInstanceLogic.shouldDefer(
            myPID: 7,
            myBundleId: "com.quickbar.desktop",
            myExecutablePath: prodExec,
            others: [existing]
        )
        XCTAssertEqual(winner, existing)
    }

    func testDevCopyWithDifferentBundleIdStillDefers() {
        // The bug: a copied dev build (com.quickbar.qbcheck) ran beside the
        // installed app because the guard compared bundle ids only.
        let dev = SingleInstanceLogic.Candidate(
            pid: 99,
            bundleId: "com.quickbar.qbcheck",
            executablePath: "/tmp/QBCheck.app/Contents/MacOS/Quickbar"
        )
        let winner = SingleInstanceLogic.shouldDefer(
            myPID: 7,
            myBundleId: "com.quickbar.desktop",
            myExecutablePath: prodExec,
            others: [dev]
        )
        XCTAssertEqual(winner, dev)
    }

    func testUnrelatedAppIsIgnored() {
        let other = SingleInstanceLogic.Candidate(
            pid: 5,
            bundleId: "com.apple.finder",
            executablePath: "/System/Library/CoreServices/Finder.app/Contents/MacOS/Finder"
        )
        XCTAssertNil(
            SingleInstanceLogic.shouldDefer(
                myPID: 7,
                myBundleId: "com.quickbar.desktop",
                myExecutablePath: prodExec,
                others: [other]
            )
        )
    }

    func testSelfIsIgnored() {
        let me = SingleInstanceLogic.Candidate(
            pid: 7,
            bundleId: "com.quickbar.desktop",
            executablePath: prodExec
        )
        XCTAssertNil(
            SingleInstanceLogic.shouldDefer(
                myPID: 7,
                myBundleId: "com.quickbar.desktop",
                myExecutablePath: prodExec,
                others: [me]
            )
        )
    }

    func testAllowMultiFlagNeedsExactOne() {
        XCTAssertTrue(
            SingleInstanceLogic.allowsMultipleInstances(environment: ["QUICKBAR_ALLOW_MULTI": "1"])
        )
        XCTAssertFalse(SingleInstanceLogic.allowsMultipleInstances(environment: [:]))
        XCTAssertFalse(
            SingleInstanceLogic.allowsMultipleInstances(environment: ["QUICKBAR_ALLOW_MULTI": "0"])
        )
    }

    func testQuickbarBundleDetection() {
        XCTAssertTrue(SingleInstanceLogic.isQuickbarGUIBundle(prodExec))
        XCTAssertTrue(
            SingleInstanceLogic.isQuickbarGUIBundle("/tmp/QBCheck.app/Contents/MacOS/Quickbar")
        )
        XCTAssertFalse(
            SingleInstanceLogic.isQuickbarGUIBundle("/tmp/QBCheck.app/Contents/MacOS/quickbar-daemon")
        )
        XCTAssertFalse(SingleInstanceLogic.isQuickbarGUIBundle("/usr/local/bin/quickbar-cli"))
    }
}