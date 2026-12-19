import Foundation

/// Persistence keys aligned with legacy web `localStorage` names.
public enum LocalStoreKeys {
    public static let searchHistory = "quickbar.searchHistory"
    public static let creatorPromptDraft = "quickbar.creatorPromptDraft"
    public static let creatorTrialAfterCreate = "quickbar.creatorTrialAfterCreate"
    public static let groupCollapsed = "quickbar.groupCollapsed"
    public static let toolExpanded = "quickbar.toolExpanded"
}

public protocol KeyValueStore: AnyObject {
    func string(forKey key: String) -> String?
    func set(_ value: String?, forKey key: String)
    func removeObject(forKey key: String)
}

extension UserDefaults: KeyValueStore {
    public func set(_ value: String?, forKey key: String) {
        if let value {
            set(value as Any, forKey: key)
        } else {
            removeObject(forKey: key)
        }
    }
}

/// In-memory store for tests.
public final class MemoryKeyValueStore: KeyValueStore {
    private var values: [String: String] = [:]

    public init(values: [String: String] = [:]) {
        self.values = values
    }

    public func string(forKey key: String) -> String? { values[key] }

    public func set(_ value: String?, forKey key: String) {
        if let value {
            values[key] = value
        } else {
            values.removeValue(forKey: key)
        }
    }

    public func removeObject(forKey key: String) {
        values.removeValue(forKey: key)
    }
}

// MARK: - Search history (ghost completion)

public enum SearchHistoryStore {
    public static let maxEntries = 40

    public static func load(from store: KeyValueStore) -> [String] {
        guard let raw = store.string(forKey: LocalStoreKeys.searchHistory),
              let data = raw.data(using: .utf8),
              let parsed = try? JSONDecoder().decode([String].self, from: data)
        else { return [] }
        return parsed
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { $0.count >= 2 }
            .prefix(maxEntries)
            .map { $0 }
    }

    public static func push(_ query: String, into store: KeyValueStore) {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard q.count >= 2 else { return }
        var prev = load(from: store).filter { $0.lowercased() != q.lowercased() }
        prev.insert(q, at: 0)
        if prev.count > maxEntries { prev = Array(prev.prefix(maxEntries)) }
        if let data = try? JSONEncoder().encode(prev),
           let raw = String(data: data, encoding: .utf8) {
            store.set(raw, forKey: LocalStoreKeys.searchHistory)
        }
    }

    public static func pushAction(
        toolId: String,
        actionId: String,
        label: String?,
        model: String?,
        into store: KeyValueStore
    ) {
        let trimmed = (label ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.count >= 2 { push(trimmed, into: store) }
        let path: String
        if let model, !model.isEmpty {
            path = "\(toolId)/\(actionId):\(model)"
        } else {
            path = "\(toolId)/\(actionId)"
        }
        if path.count >= 2 { push(path, into: store) }
    }

    public static func clear(from store: KeyValueStore) {
        store.removeObject(forKey: LocalStoreKeys.searchHistory)
    }
}

// MARK: - Creator prompt draft

public enum PromptDraftStore {
    public static func load(from store: KeyValueStore) -> String {
        store.string(forKey: LocalStoreKeys.creatorPromptDraft) ?? ""
    }

    public static func save(_ value: String, into store: KeyValueStore) {
        store.set(value, forKey: LocalStoreKeys.creatorPromptDraft)
    }

    public static func clear(from store: KeyValueStore) {
        store.removeObject(forKey: LocalStoreKeys.creatorPromptDraft)
    }
}

public enum CreatorTrialToggleStore {
    public static func load(from store: KeyValueStore) -> Bool {
        guard let raw = store.string(forKey: LocalStoreKeys.creatorTrialAfterCreate) else {
            return CreatorCreateFlowLogic.trialToggleDefault
        }
        return raw != "0" && raw.lowercased() != "false"
    }

    public static func save(_ enabled: Bool, into store: KeyValueStore) {
        store.set(enabled ? "1" : "0", forKey: LocalStoreKeys.creatorTrialAfterCreate)
    }
}

// MARK: - Group collapse / tool expand maps

public enum JsonMapStore {
    public static func loadBoolMap(key: String, from store: KeyValueStore) -> [String: Bool] {
        guard let raw = store.string(forKey: key),
              let data = raw.data(using: .utf8),
              let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return [:] }
        var out: [String: Bool] = [:]
        for (k, v) in obj {
            if let b = v as? Bool, b {
                out[k] = true
            } else if let n = v as? NSNumber, n.boolValue {
                out[k] = true
            }
        }
        return out
    }

    public static func saveBoolMap(_ map: [String: Bool], key: String, into store: KeyValueStore) {
        let obj = map.filter { $0.value }
        guard let data = try? JSONSerialization.data(withJSONObject: obj, options: []),
              let raw = String(data: data, encoding: .utf8)
        else { return }
        store.set(raw, forKey: key)
    }
}

public final class GroupCollapseStore {
    private let store: KeyValueStore
    public private(set) var collapsed: [String: Bool]

    public init(store: KeyValueStore = UserDefaults.standard) {
        self.store = store
        self.collapsed = JsonMapStore.loadBoolMap(key: LocalStoreKeys.groupCollapsed, from: store)
    }

    public func isCollapsed(_ name: String) -> Bool {
        collapsed[name] == true
    }

    public func setCollapsed(_ name: String, _ value: Bool) {
        if value {
            collapsed[name] = true
        } else {
            collapsed.removeValue(forKey: name)
        }
        persist()
    }

    public func toggle(_ name: String) {
        setCollapsed(name, !isCollapsed(name))
    }

    public func setAll(_ names: [String], collapsed value: Bool) {
        if value {
            for n in names { collapsed[n] = true }
        } else {
            for n in names { collapsed.removeValue(forKey: n) }
        }
        persist()
    }

    private func persist() {
        JsonMapStore.saveBoolMap(collapsed, key: LocalStoreKeys.groupCollapsed, into: store)
    }
}

public final class ToolExpandStore {
    private let store: KeyValueStore
    public private(set) var expanded: [String: Bool]

    public init(store: KeyValueStore = UserDefaults.standard) {
        self.store = store
        self.expanded = JsonMapStore.loadBoolMap(key: LocalStoreKeys.toolExpanded, from: store)
    }

    public func isExpanded(_ toolId: String) -> Bool {
        expanded[toolId] == true
    }

    public func setExpanded(_ toolId: String, _ value: Bool) {
        if value {
            expanded[toolId] = true
        } else {
            expanded.removeValue(forKey: toolId)
        }
        JsonMapStore.saveBoolMap(expanded, key: LocalStoreKeys.toolExpanded, into: store)
    }

    public func toggle(_ toolId: String) {
        setExpanded(toolId, !isExpanded(toolId))
    }
}
