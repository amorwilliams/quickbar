import XCTest
@testable import QuickbarKit

final class DaemonStartupGuidanceTests: XCTestCase {
    func testTimeoutMapsToChineseGuidance() {
        let msg = DaemonStartupGuidance.message(
            for: .failed("daemon did not become ready within 8.0s")
        )
        XCTAssertEqual(msg?.kind, .daemonTimeout)
        XCTAssertTrue(msg?.title.contains("超时") == true)
        XCTAssertTrue(msg?.body.contains("可移除卷") == true)
        XCTAssertTrue(msg?.showRetryDaemon == true)
        XCTAssertTrue(msg?.showOpenSettings == true)
    }

    func testNotRunningErrorMapsToTimeoutGuidance() {
        let msg = DaemonStartupGuidance.message(error: IPCError.notRunning)
        XCTAssertEqual(msg?.kind, .daemonTimeout)
        XCTAssertTrue(msg?.showRetryDaemon == true)
    }

    func testModelsHintWithVolumesPath() {
        let hint = "需要访问可移除卷才能读取模型目录（/Volumes/RB 2T/AI/Models/splash-local）。"
        let msg = DaemonStartupGuidance.message(modelsHint: hint)
        XCTAssertEqual(msg?.kind, .removableVolumeAccess)
        XCTAssertTrue(msg?.body.contains("系统设置") == true)
    }

    func testSettingsURLCandidatesPreferRemovableVolumes() {
        let urls = DaemonStartupGuidance.settingsURLCandidates()
        XCTAssertFalse(urls.isEmpty)
        XCTAssertTrue(
            urls.contains { $0.absoluteString.contains("Privacy_RemovableVolumes") }
        )
        XCTAssertTrue(
            urls.contains { $0.absoluteString.contains("Privacy_FilesAndFolders") }
        )
    }

    func testLooksLikeRemovableVolumeIssue() {
        XCTAssertTrue(DaemonStartupGuidance.looksLikeRemovableVolumeIssue("path /Volumes/Disk"))
        XCTAssertTrue(DaemonStartupGuidance.looksLikeRemovableVolumeIssue("需要访问可移除卷"))
        XCTAssertFalse(DaemonStartupGuidance.looksLikeRemovableVolumeIssue("network error"))
    }

    func testRunningStatusYieldsNoMessage() {
        XCTAssertNil(DaemonStartupGuidance.message(for: .running(pid: 1)))
        XCTAssertNil(DaemonStartupGuidance.message(for: .starting))
    }
}
