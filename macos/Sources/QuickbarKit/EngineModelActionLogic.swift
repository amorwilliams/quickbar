import Foundation

/// Pure presentation state for a Settings engine-model row button.
public enum EngineModelRowAction: Equatable, Sendable {
    /// Currently active model — show 「当前」, disable switch.
    case current
    /// Installed — 「切换」.
    case switchModel
    /// Not installed, engine supports pull — 「下载」 / 「下载（size）」.
    case download(title: String)
    /// Pull in progress — 「下载中…」, disabled.
    case downloading
    /// Not installed and engine cannot pull (Splash) — muted label + open-dir affordance.
    case missingLocal
}

/// How to render the recommended / catalog suggestion block.
public enum RecommendedModelsBlock: Equatable {
    case hidden
    case allInstalled
    case downloadable([RecommendedEmbeddingModel])
}

/// Button-state and recommended-list filtering for the 模型引擎 Settings page.
/// Keep View free of install/download branching.
public enum EngineModelActionLogic {
    /// Installed when both signals agree the model is present locally.
    public static func isPresentLocally(_ model: EngineModelView) -> Bool {
        model.installed && model.available
    }

    public static func rowAction(
        for model: EngineModelView,
        isPulling: Bool
    ) -> EngineModelRowAction {
        if isPulling, !isPresentLocally(model), model.downloadable {
            return .downloading
        }
        if isPresentLocally(model) {
            return model.active ? .current : .switchModel
        }
        if model.downloadable {
            return .download(title: downloadButtonTitle(sizeHint: model.sizeHint))
        }
        return .missingLocal
    }

    public static func downloadButtonTitle(sizeHint: String?) -> String {
        let hint = sizeHint?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if hint.isEmpty { return "下载" }
        return "下载（\(hint)）"
    }

    /// Case-insensitive match: exact id, untagged base name, and `:latest` equivalence.
    public static func modelIdsMatch(_ a: String, _ b: String) -> Bool {
        let left = normalizeModelId(a)
        let right = normalizeModelId(b)
        if left.isEmpty || right.isEmpty { return false }
        if left == right { return true }

        let (baseA, tagA) = splitModelId(left)
        let (baseB, tagB) = splitModelId(right)
        guard baseA == baseB, !baseA.isEmpty else { return false }

        // Untagged id matches any tag of the same base (and vice versa).
        if tagA == nil || tagB == nil { return true }

        // `:latest` ≡ untagged only — not every other tag.
        let aLatest = tagA == "latest"
        let bLatest = tagB == "latest"
        if aLatest && bLatest { return true }
        return tagA == tagB
    }

    public static func isInstalled(id: String, among installedIds: [String]) -> Bool {
        installedIds.contains { modelIdsMatch(id, $0) }
    }

    public static func filterRecommended(
        _ recommended: [RecommendedEmbeddingModel],
        installedIds: [String]
    ) -> RecommendedModelsBlock {
        guard !recommended.isEmpty else { return .hidden }
        let pending = recommended.filter { !isInstalled(id: $0.id, among: installedIds) }
        if pending.isEmpty { return .allInstalled }
        return .downloadable(pending)
    }

    public static func installedModelIds(from models: [EngineModelView]) -> [String] {
        models.filter(isPresentLocally).map(\.id)
    }

    // MARK: - Private

    private static func normalizeModelId(_ raw: String) -> String {
        raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
    }

    private static func splitModelId(_ normalized: String) -> (base: String, tag: String?) {
        guard let idx = normalized.firstIndex(of: ":") else {
            return (normalized, nil)
        }
        let base = String(normalized[..<idx])
        let tag = String(normalized[normalized.index(after: idx)...])
        if tag.isEmpty { return (base, nil) }
        return (base, tag)
    }
}
