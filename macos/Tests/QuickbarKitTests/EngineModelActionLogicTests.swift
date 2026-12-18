import XCTest
@testable import QuickbarKit

final class EngineModelActionLogicTests: XCTestCase {
    func testInstalledModelShowsSwitch() {
        let m = EngineModelView(
            id: "qwen3:8b",
            available: true,
            installed: true,
            downloadable: true,
            active: false
        )
        XCTAssertEqual(EngineModelActionLogic.rowAction(for: m, isPulling: false), .switchModel)
    }

    func testUnavailableDownloadableShowsDownload() {
        let m = EngineModelView(
            id: "bge-m3",
            available: false,
            installed: false,
            downloadable: true,
            sizeHint: "约 1.2GB"
        )
        XCTAssertEqual(
            EngineModelActionLogic.rowAction(for: m, isPulling: false),
            .download(title: "下载（约 1.2GB）")
        )
        XCTAssertEqual(EngineModelActionLogic.downloadButtonTitle(sizeHint: nil), "下载")
    }

    func testUnavailableNonDownloadableSplashShowsMissingLocal() {
        let m = EngineModelView(
            id: "local/missing",
            engineId: "splash",
            available: false,
            installed: false,
            downloadable: false,
            detail: "/tmp/models/Missing"
        )
        XCTAssertEqual(EngineModelActionLogic.rowAction(for: m, isPulling: false), .missingLocal)
    }

    func testActiveModelShowsCurrent() {
        let m = EngineModelView(
            id: "local/demo",
            available: true,
            installed: true,
            downloadable: false,
            active: true
        )
        XCTAssertEqual(EngineModelActionLogic.rowAction(for: m, isPulling: false), .current)
    }

    func testPullingShowsDownloading() {
        let m = EngineModelView(
            id: "bge-m3",
            available: false,
            installed: false,
            downloadable: true
        )
        XCTAssertEqual(EngineModelActionLogic.rowAction(for: m, isPulling: true), .downloading)
    }

    func testRecommendedFilteredWhenInstalledTagVariants() {
        let recommended = [
            RecommendedEmbeddingModel(id: "qwen3-embedding:0.6b", label: "Qwen", sizeHint: "639MB"),
            RecommendedEmbeddingModel(id: "bge-m3", label: "BGE", sizeHint: "1.2GB"),
        ]

        // Exact id
        XCTAssertEqual(
            EngineModelActionLogic.filterRecommended(recommended, installedIds: ["qwen3-embedding:0.6b"]),
            .downloadable([recommended[1]])
        )

        // Base name / untagged
        XCTAssertEqual(
            EngineModelActionLogic.filterRecommended(recommended, installedIds: ["bge-m3:latest"]),
            .downloadable([recommended[0]])
        )

        // :latest equivalence on the recommended side
        XCTAssertTrue(EngineModelActionLogic.modelIdsMatch("qwen3-embedding", "qwen3-embedding:latest"))
        XCTAssertTrue(EngineModelActionLogic.modelIdsMatch("Qwen3-Embedding:0.6b", "qwen3-embedding:0.6b"))
        XCTAssertFalse(EngineModelActionLogic.modelIdsMatch("qwen3-embedding:0.6b", "qwen3-embedding:8b"))

        // Everything installed → collapse
        XCTAssertEqual(
            EngineModelActionLogic.filterRecommended(
                recommended,
                installedIds: ["qwen3-embedding:0.6b", "bge-m3"]
            ),
            .allInstalled
        )

        XCTAssertEqual(
            EngineModelActionLogic.filterRecommended([], installedIds: ["x"]),
            .hidden
        )
    }

    func testEngineModelViewDecodesLegacyPayload() throws {
        let json = """
        {"id":"m1","label":"M1","engineId":"ollama","kind":"embedding","available":true,"active":false}
        """.data(using: .utf8)!
        let m = try JSONDecoder().decode(EngineModelView.self, from: json)
        XCTAssertTrue(m.installed)
        XCTAssertFalse(m.downloadable)
        XCTAssertTrue(m.available)
    }

    func testEngineModelViewDecodesNewFields() throws {
        let json = """
        {"id":"local/x","label":"X","engineId":"splash","kind":"chat","available":false,"installed":false,"downloadable":false}
        """.data(using: .utf8)!
        let m = try JSONDecoder().decode(EngineModelView.self, from: json)
        XCTAssertFalse(m.installed)
        XCTAssertFalse(m.downloadable)
        XCTAssertEqual(EngineModelActionLogic.rowAction(for: m, isPulling: false), .missingLocal)
    }
}
