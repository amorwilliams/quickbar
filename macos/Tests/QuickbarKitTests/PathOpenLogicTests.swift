import XCTest
@testable import QuickbarKit

final class PathOpenLogicTests: XCTestCase {
    func testDirectoriesAreRevealedNotLaunched() {
        let dataDir = "/Users/x/Library/Application Support/com.quickbar.app"
        XCTAssertTrue(PathOpenLogic.looksLikeAppBundleName(dataDir))
        XCTAssertEqual(
            PathOpenLogic.action(forPath: dataDir, isDirectory: true),
            .revealInFinder
        )
    }

    func testFilesOpenWithDefaultApp() {
        XCTAssertEqual(
            PathOpenLogic.action(forPath: "/tmp/daemon.log", isDirectory: false),
            .openWithDefaultApp
        )
    }

    func testEmptyPathFallsBackToReveal() {
        XCTAssertEqual(PathOpenLogic.action(forPath: "  ", isDirectory: false), .revealInFinder)
    }

    func testIsDirectoryDetectsRealFoldersAndMissingPaths() {
        XCTAssertTrue(PathOpenLogic.isDirectory(NSTemporaryDirectory()))
        XCTAssertFalse(PathOpenLogic.isDirectory("/tmp/definitely-missing-quickbar-path"))
    }
}

final class QuickbarPathsTests: XCTestCase {
    func testDataDirEnvironmentOverrideWins() {
        let url = QuickbarPaths.dataDir(env: ["QUICKBAR_DATA": "/tmp/qb-test-data"])
        XCTAssertEqual(url.path, "/tmp/qb-test-data")
    }

    func testDefaultDataDirIsNotAnAppSuffixedFolder() {
        let home = URL(fileURLWithPath: NSTemporaryDirectory())
            .appendingPathComponent("qb-home-\(UUID().uuidString)", isDirectory: true)
        let url = QuickbarPaths.dataDir(env: [:], home: home)
        XCTAssertEqual(url.lastPathComponent, "com.quickbar.desktop")
        XCTAssertFalse(url.lastPathComponent.hasSuffix(".app"))
    }

    func testLegacyDirIsNeverChosenByTheApp() {
        // The daemon migrates the legacy `.app` folder; the app must keep using
        // the current name so both sides agree on socket / runtime paths.
        let home = URL(fileURLWithPath: NSTemporaryDirectory())
            .appendingPathComponent("qb-home-\(UUID().uuidString)", isDirectory: true)
        let legacy = home.appendingPathComponent("Library/Application Support/com.quickbar.app")
        try? FileManager.default.createDirectory(at: legacy, withIntermediateDirectories: true)
        XCTAssertEqual(
            QuickbarPaths.dataDir(env: [:], home: home).lastPathComponent,
            "com.quickbar.desktop"
        )
    }
}
