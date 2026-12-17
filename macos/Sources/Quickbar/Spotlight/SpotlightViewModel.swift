import AppKit
import Foundation
import QuickbarKit

enum SpotlightTab: Int {
    case tools = 0
    case create = 1
    case history = 2
}

enum SpotlightMode {
    case collapsed
    case searchResults
    case allTools
}

@MainActor
final class SpotlightViewModel {
    let client: IPCClient

    private(set) var query: String = ""
    private(set) var mode: SpotlightMode = .collapsed
    private(set) var tab: SpotlightTab = .tools
    private(set) var tools: [ToolView] = []
    private(set) var hits: [SearchHit] = []
    private(set) var selectedIndex: Int = 0
    private(set) var emptyPlaceholder: String = "输入以搜索动作"
    private(set) var lastMessage: String?

    var onChange: (() -> Void)?

    private var searchTask: Task<Void, Never>?

    init(client: IPCClient) {
        self.client = client
    }

    func bootstrap() async {
        await refreshAll()
    }

    func refreshAll() async {
        do {
            tools = try await client.listTools()
            if !query.isEmpty {
                hits = try await client.searchTools(query: query)
            }
            notify()
        } catch {
            lastMessage = error.localizedDescription
            notify()
        }
    }

    func reloadTools() async throws {
        tools = try await client.reload()
        notify()
    }

    func handleEvent(_ frame: EventFrame) {
        switch frame.event {
        case "tools-changed", "status-changed":
            Task { await refreshAll() }
        default:
            break
        }
    }

    func setQuery(_ q: String) {
        query = q
        searchTask?.cancel()
        if q.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            mode = .collapsed
            hits = []
            selectedIndex = 0
            notify()
            return
        }
        mode = .searchResults
        searchTask = Task {
            try? await Task.sleep(nanoseconds: 80_000_000)
            guard !Task.isCancelled else { return }
            do {
                let result = try await client.searchTools(query: q)
                guard !Task.isCancelled else { return }
                hits = result
                selectedIndex = 0
                emptyPlaceholder = result.isEmpty ? "无匹配结果" : ""
                notify()
            } catch {
                lastMessage = error.localizedDescription
                notify()
            }
        }
    }

    func expandAllTools() {
        mode = .allTools
        selectedIndex = 0
        notify()
    }

    func moveSelection(delta: Int) {
        let count = currentRows().count
        guard count > 0 else { return }
        selectedIndex = (selectedIndex + delta + count) % count
        notify()
    }

    func cancelEsc() -> SpotlightEscAction {
        if mode == .allTools {
            mode = query.isEmpty ? .collapsed : .searchResults
            notify()
            return .collapse
        }
        if !query.isEmpty {
            query = ""
            hits = []
            mode = .collapsed
            selectedIndex = 0
            notify()
            return .clear
        }
        return .hide
    }

    func selectTab(_ index: Int) {
        tab = SpotlightTab(rawValue: index) ?? .tools
        notify()
    }

    func selectTab(_ tab: SpotlightTab) {
        self.tab = tab
        notify()
    }

    func currentRows() -> [ResultsTableView.ResultRow] {
        switch mode {
        case .collapsed:
            return []
        case .searchResults:
            return hits.map { hit in
                let requires = tools
                    .first(where: { $0.id == hit.toolId })?
                    .actions
                    .first(where: { $0.id == hit.actionId })?
                    .requiresConfirm ?? false
                return .init(
                    toolId: hit.toolId,
                    actionId: hit.actionId,
                    modelId: hit.modelId,
                    title: hit.label,
                    subtitle: "\(hit.toolName) · \(hit.matchKind.rawValue)",
                    requiresConfirm: requires
                )
            }
        case .allTools:
            var rows: [ResultsTableView.ResultRow] = []
            for tool in tools {
                for action in tool.actions where action.id != "start" || tool.models.isEmpty {
                    rows.append(.init(
                        toolId: tool.id,
                        actionId: action.id,
                        modelId: action.model,
                        title: "\(tool.name) · \(action.label)",
                        subtitle: tool.status.label,
                        requiresConfirm: action.requiresConfirm || action.confirm
                    ))
                }
                for model in tool.models {
                    rows.append(.init(
                        toolId: tool.id,
                        actionId: "start",
                        modelId: model.id,
                        title: "启动 \(model.label)",
                        subtitle: tool.name,
                        requiresConfirm: false
                    ))
                }
            }
            return rows
        }
    }

    func contentHeight() -> CGFloat {
        switch mode {
        case .collapsed:
            return SpotlightGeometry.collapsedHeight
        case .searchResults, .allTools:
            let rows = currentRows()
            if rows.isEmpty {
                return SpotlightGeometry.collapsedHeight + 64
            }
            let list = CGFloat(rows.count) * 50 + 16
            return SpotlightGeometry.collapsedHeight + min(list, 520)
        }
    }

    func runSelected(confirmHandler: @escaping (String) -> Bool) async {
        let rows = currentRows()
        guard selectedIndex >= 0, selectedIndex < rows.count else { return }
        let row = rows[selectedIndex]
        await run(row: row, confirmHandler: confirmHandler)
    }

    func run(row: ResultsTableView.ResultRow, confirmHandler: @escaping (String) -> Bool) async {
        var confirmed: Bool? = nil
        if row.requiresConfirm {
            let ok = confirmHandler("确认执行 \(row.title)？")
            guard ok else { return }
            confirmed = true
        }
        do {
            let result = try await client.run(
                tool: row.toolId,
                action: row.actionId,
                model: row.modelId,
                confirmed: confirmed,
                source: "panel"
            )
            lastMessage = result.message
            notify()
        } catch let IPCError.remote(msg, _) where msg.lowercased().contains("confirm") {
            let ok = confirmHandler(msg)
            guard ok else { return }
            do {
                let result = try await client.run(
                    tool: row.toolId,
                    action: row.actionId,
                    model: row.modelId,
                    confirmed: true,
                    source: "panel"
                )
                lastMessage = result.message
                notify()
            } catch {
                lastMessage = error.localizedDescription
                notify()
            }
        } catch {
            lastMessage = error.localizedDescription
            notify()
        }
    }

    private func notify() {
        onChange?()
    }
}

enum SpotlightEscAction {
    case clear
    case collapse
    case hide
}
