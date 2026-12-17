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
    private let kvStore: KeyValueStore
    private let groupCollapse: GroupCollapseStore
    private let toolExpand: ToolExpandStore

    private(set) var query: String = ""
    private(set) var mode: SpotlightMode = .collapsed
    private(set) var tab: SpotlightTab = .tools
    private(set) var tools: [ToolView] = []
    private(set) var mergedHits: [ActionMatch] = []
    private(set) var selectedIndex: Int = 0
    private(set) var emptyPlaceholder: String = "输入以搜索动作"
    private(set) var lastMessage: String?
    private(set) var toastMessage: String?
    private(set) var isRunning = false
    private(set) var ghost: GhostSuggestion?
    private(set) var theme: ThemeStatus?
    private(set) var opacityPercent: UInt8 = 93

    // Create tab
    private(set) var creatorPrompt: String = ""
    private(set) var creatorProviders: [ProviderStatus] = []
    private(set) var creatorProviderId: String = "pi"
    private(set) var creatorDraft: CreatorDraftView?
    private(set) var creatorChatLines: [CreatorChatLine] = []
    private(set) var creatorBusy = false
    private(set) var creatorError: String?
    private(set) var creatorDetailsExpanded = false

    // History tab
    private(set) var historyQuery: String = ""
    private(set) var auditTail: [AuditRecord] = []
    private(set) var historyHits: [HistoryHit] = []
    private(set) var historyProvider: String = "none"
    private(set) var historyDegraded = false
    private(set) var historyError: String?
    private(set) var historyLoading = false
    private(set) var historySelectedIndex: Int = 0

    func setSelectedIndex(_ index: Int) {
        selectedIndex = SpotlightKeyboard.clampSelection(index, count: max(toolSelectionCount(), 1))
    }

    func setHistorySelectedIndex(_ index: Int) {
        historySelectedIndex = SpotlightKeyboard.clampSelection(index, count: max(historyDisplayRows().count, 1))
        notify()
    }

    var onChange: (() -> Void)?
    /// Called right before an action is sent to the daemon so the panel can
    /// dismiss without restoring the previous app (the action may open one).
    var onActionWillRun: (() -> Void)?

    private var searchTask: Task<Void, Never>?
    private var suggestTask: Task<Void, Never>?
    private var suggestCache: [String: [ActionMatch]] = [:]
    private var suggestDebounce = DebouncedSearch()
    private var historyDebounce = DebouncedSearch()
    private var liveEvents: [CreatorEvent] = []
    private var visibleHeight: CGFloat = 900

    init(client: IPCClient, store: KeyValueStore = UserDefaults.standard) {
        self.client = client
        self.kvStore = store
        self.groupCollapse = GroupCollapseStore(store: store)
        self.toolExpand = ToolExpandStore(store: store)
        self.creatorPrompt = PromptDraftStore.load(from: store)
    }

    func setVisibleHeight(_ h: CGFloat) {
        visibleHeight = max(h, 400)
    }

    func bootstrap() async {
        await refreshAll()
        await refreshCreatorBootstrap()
        await refreshAuditTail()
        do {
            theme = try await client.themeGet()
            opacityPercent = try await client.spotlightOpacityGet()
        } catch {
            // defaults
        }
        notify()
    }

    func refreshAll() async {
        do {
            tools = try await client.listTools()
            if !query.isEmpty {
                await recomputeSearch(query: query)
            }
            notify()
        } catch {
            lastMessage = error.localizedDescription
            toastMessage = error.localizedDescription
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
        case "creator-changed":
            Task { await refreshCreatorDraft() }
        case "creator-event":
            if let payload = frame.payload {
                appendCreatorEventPayload(payload)
            }
        case "prefs-changed", "theme-changed", "spotlight-opacity-changed", "ai-suggestions-changed":
            Task {
                theme = try? await client.themeGet()
                opacityPercent = (try? await client.spotlightOpacityGet()) ?? opacityPercent
                notify()
            }
        default:
            break
        }
    }

    // MARK: - Tools / search

    func setQuery(_ q: String) {
        query = q
        searchTask?.cancel()
        suggestTask?.cancel()
        suggestDebounce.cancel()
        if q.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            mode = .collapsed
            mergedHits = []
            ghost = nil
            selectedIndex = 0
            emptyPlaceholder = "输入以搜索动作"
            notify()
            return
        }
        mode = .searchResults
        searchTask = Task {
            try? await Task.sleep(nanoseconds: 80_000_000)
            guard !Task.isCancelled else { return }
            await recomputeSearch(query: q)
            scheduleSuggest(query: q)
        }
    }

    private func recomputeSearch(query q: String) async {
        let local = ActionSearch.rankActionMatches(tools: tools, query: q)
        var index: [SearchHit] = []
        do {
            index = try await client.searchTools(query: q)
        } catch {
            lastMessage = error.localizedDescription
        }
        var merged = ActionSearch.mergeSearchHits(local: local, index: index, tools: tools)
        if let cached = suggestCache[q.lowercased()] {
            let validated = SuggestionValidator.validated(cached, tools: tools)
            merged = dedupeAppend(merged, validated)
        }
        if ActionSearch.shouldShowAiCreate(query: q, hitCount: merged.count) {
            let create = ActionMatch(
                toolId: "",
                toolName: "AI",
                actionId: "ai_create",
                label: "用 AI 创建「\(q.trimmingCharacters(in: .whitespacesAndNewlines))」",
                key: "ai_create",
                kind: .aiCreate,
                score: 0.1,
                source: .aiCreate
            )
            if !merged.contains(where: { $0.kind == .aiCreate }) {
                merged.append(create)
            }
        }
        mergedHits = merged
        selectedIndex = SpotlightKeyboard.clampSelection(selectedIndex, count: merged.count)
        emptyPlaceholder = merged.isEmpty ? "无匹配结果" : ""
        let history = SearchHistoryStore.load(from: kvStore)
        ghost = GhostCompletion.suggest(query: q, history: history, matches: merged)
        notify()
    }

    private func scheduleSuggest(query q: String) {
        let key = q.lowercased()
        if suggestCache[key] != nil { return }
        guard ActionSearch.looksLikeNaturalLanguage(q) || mergedHits.count < 3 else { return }
        _ = suggestDebounce.schedule(delay: 0.35) { [weak self] gen in
            Task { @MainActor in
                guard let self, self.suggestDebounce.isCurrent(gen) else { return }
                self.suggestTask?.cancel()
                self.suggestTask = Task {
                    do {
                        let candidates = try await self.client.suggestTools(query: q)
                        guard !Task.isCancelled else { return }
                        let mapped = ActionSearch.mapSuggestions(candidates, tools: self.tools)
                        let validated = SuggestionValidator.validated(mapped, tools: self.tools)
                        self.suggestCache[key] = validated
                        if self.query == q {
                            await self.recomputeSearch(query: q)
                        }
                    } catch {
                        // Suggest is best-effort; keep local results.
                    }
                }
            }
        }
    }

    private func dedupeAppend(_ base: [ActionMatch], _ extra: [ActionMatch]) -> [ActionMatch] {
        var byKey: [String: ActionMatch] = [:]
        for m in base { byKey[m.mergeKey] = m }
        for m in extra {
            if byKey[m.mergeKey] == nil {
                byKey[m.mergeKey] = m
            }
        }
        return byKey.values.sorted { a, b in
            if a.score != b.score { return a.score > b.score }
            return a.label.localizedStandardCompare(b.label) == .orderedAscending
        }
    }

    func expandAllTools() {
        mode = .allTools
        selectedIndex = 0
        notify()
    }

    func acceptGhost() {
        guard let ghost else {
            expandAllTools()
            return
        }
        switch ghost.kind {
        case .aiCreate:
            transferQueryToCreator()
            selectTab(.create)
        case .match, .history:
            query += ghost.suffix
            self.ghost = nil
            setQuery(query)
        }
        notify()
    }

    func moveSelection(delta: Int) {
        switch tab {
        case .tools:
            let count = toolSelectionCount()
            selectedIndex = SpotlightKeyboard.moveSelection(current: selectedIndex, delta: delta, count: count)
        case .history:
            let count = historyDisplayRows().count
            historySelectedIndex = SpotlightKeyboard.moveSelection(
                current: historySelectedIndex, delta: delta, count: count
            )
        case .create:
            break
        }
        notify()
    }

    func cancelEsc() -> SpotlightEscAction {
        if tab == .create {
            if creatorBusy {
                Task { await creatorCancel() }
            } else {
                selectTab(.tools)
            }
            return .collapse
        }
        if tab == .history {
            if !historyQuery.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                historyQuery = ""
                historyHits = []
                historyDegraded = false
                historyError = nil
                historySelectedIndex = 0
                notify()
            } else {
                selectTab(.tools)
            }
            return .collapse
        }
        if mode == .allTools {
            mode = query.isEmpty ? .collapsed : .searchResults
            notify()
            return .collapse
        }
        if !query.isEmpty {
            query = ""
            mergedHits = []
            ghost = nil
            mode = .collapsed
            selectedIndex = 0
            notify()
            return .clear
        }
        return .hide
    }

    func selectTab(_ index: Int) {
        selectTab(SpotlightTab(rawValue: index) ?? .tools)
    }

    func selectTab(_ tab: SpotlightTab) {
        self.tab = tab
        if tab == .history {
            Task { await refreshAuditTail() }
        }
        if tab == .create {
            Task { await refreshCreatorBootstrap() }
        }
        notify()
    }

    /// Left/Right on a selected group or tool header: Left collapses, Right
    /// expands. Actions and empty rows are left untouched.
    func adjustSelectedToolExpansion(delta: Int) {
        guard tab == .tools, mode == .allTools, delta != 0 else { return }
        let rows = navigableToolDisplayRows()
        guard selectedIndex >= 0, selectedIndex < rows.count else { return }
        switch rows[selectedIndex] {
        case .groupHeader(let name, let collapsed, _):
            if delta > 0 {
                if collapsed { groupCollapse.setCollapsed(name, false) }
            } else if !collapsed {
                groupCollapse.setCollapsed(name, true)
            }
        case .toolHeader(let tool, let expanded):
            if delta > 0 {
                if !expanded { toolExpand.setExpanded(tool.id, true) }
            } else if expanded {
                toolExpand.setExpanded(tool.id, false)
            }
        default:
            return
        }
        clampToolSelectionIfNeeded()
        notify()
    }

    func toggleGroup(_ name: String) {
        groupCollapse.toggle(name)
        clampToolSelectionIfNeeded()
        notify()
    }

    func toggleToolExpand(_ toolId: String) {
        toolExpand.toggle(toolId)
        clampToolSelectionIfNeeded()
        notify()
    }

    private func clampToolSelectionIfNeeded() {
        guard tab == .tools, mode == .allTools else { return }
        selectedIndex = SpotlightKeyboard.clampSelection(
            selectedIndex,
            count: max(navigableToolDisplayRows().count, 1)
        )
    }

    func isGroupCollapsed(_ name: String) -> Bool { groupCollapse.isCollapsed(name) }
    func isToolExpanded(_ toolId: String) -> Bool { toolExpand.isExpanded(toolId) }

    func pin(_ toolId: String) async {
        do {
            tools = try await client.pinTool(toolId)
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func unpin(_ toolId: String) async {
        do {
            tools = try await client.unpinTool(toolId)
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func movePinned(_ toolId: String, direction: String) async {
        do {
            tools = try await client.movePinnedTool(toolId, direction: direction)
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    // MARK: - Rows

    func toolDisplayRows() -> [SpotlightRowKind] {
        switch mode {
        case .collapsed:
            return []
        case .searchResults:
            if mergedHits.isEmpty {
                return [.empty(message: emptyPlaceholder.isEmpty ? "无匹配结果" : emptyPlaceholder, showCreate: true)]
            }
            return mergedHits.map { .action(match: $0) }
        case .allTools:
            var rows: [SpotlightRowKind] = []
            let groups = ActionSearch.groupToolsInOrder(tools)
            for g in groups {
                let collapsed = groupCollapse.isCollapsed(g.name)
                rows.append(.groupHeader(name: g.name, collapsed: collapsed, count: g.tools.count))
                if collapsed { continue }
                for tool in g.tools {
                    let expanded = toolExpand.isExpanded(tool.id)
                    rows.append(.toolHeader(tool: tool, expanded: expanded))
                    if expanded {
                        for target in expandedActions(for: tool) {
                            rows.append(.action(match: target))
                        }
                    }
                }
            }
            if rows.isEmpty {
                rows.append(.empty(message: "暂无工具", showCreate: true))
            }
            return rows
        }
    }

    /// Every row in the full tool list is keyboard-selectable, including group
    /// headers so they can be expanded / collapsed with Return.
    func navigableToolDisplayRows() -> [SpotlightRowKind] {
        toolDisplayRows()
    }

    func toolSelectionCount() -> Int {
        switch mode {
        case .collapsed: return 0
        case .searchResults: return mergedHits.count
        case .allTools: return navigableToolDisplayRows().count
        }
    }

    func selectableToolRows() -> [ActionMatch] {
        toolDisplayRows().compactMap {
            if case .action(let m) = $0 { return m }
            return nil
        }
    }

    func currentActionRows() -> [ActionMatch] {
        switch mode {
        case .collapsed: return []
        case .searchResults: return mergedHits
        case .allTools: return selectableToolRows()
        }
    }

    private func expandedActions(for tool: ToolView) -> [ActionMatch] {
        var out: [ActionMatch] = []
        for m in tool.models {
            out.append(ActionMatch(
                toolId: tool.id,
                toolName: tool.name,
                actionId: "start",
                modelId: m.id,
                label: m.label.hasPrefix("启动") ? m.label : "启动 \(m.label)",
                key: "start:\(m.id)",
                kind: .model,
                score: 0,
                pinned: tool.pinned,
                usageScore: tool.usageScore,
                statusKind: ActionSearch.statusKind(of: tool),
                statusText: ActionSearch.shortStatus(of: tool),
                iconUrl: tool.iconUrl,
                iconGlyph: tool.iconGlyph,
                source: .model
            ))
        }
        for a in tool.actions where a.id != "start" || tool.models.isEmpty {
            out.append(ActionMatch(
                toolId: tool.id,
                toolName: tool.name,
                actionId: a.id,
                modelId: a.model,
                label: a.label,
                key: a.id,
                kind: .action,
                score: 0,
                pinned: tool.pinned,
                usageScore: tool.usageScore,
                statusKind: ActionSearch.statusKind(of: tool),
                statusText: ActionSearch.shortStatus(of: tool),
                iconUrl: tool.iconUrl,
                iconGlyph: tool.iconGlyph,
                source: .local,
                requiresConfirm: a.requiresConfirm || a.confirm
            ))
        }
        return out
    }

    // MARK: - Height

    func contentHeight() -> CGFloat {
        switch tab {
        case .tools:
            let rows = toolDisplayRows()
            let list = SpotlightHeight.listContentHeight(rows: rows)
            let modeKey: String
            switch mode {
            case .collapsed: modeKey = "collapsed"
            case .searchResults: modeKey = "results"
            case .allTools: modeKey = "full"
            }
            return SpotlightHeight.toolsHeight(
                mode: modeKey,
                listContentHeight: list,
                visibleHeight: visibleHeight
            )
        case .create:
            let testLines = creatorDraft?.test?.message
                .split(whereSeparator: { $0.isNewline }).count ?? 0
            let extraResult = CGFloat(max(0, min(testLines - 1, 5))) * 15
            return SpotlightHeight.createHeight(
                chatLines: creatorChatLines.count,
                phase: CreatorChat.uiPhase(for: creatorDraft),
                detailsExpanded: creatorDetailsExpanded,
                extraResultHeight: extraResult,
                visibleHeight: visibleHeight
            )
        case .history:
            return SpotlightHeight.historyHeight(
                rowCount: historyDisplayRows().count,
                visibleHeight: visibleHeight
            )
        }
    }

    // MARK: - Run

    func runSelected(confirmHandler: @escaping (String) -> Bool) async {
        switch tab {
        case .tools:
            switch mode {
            case .collapsed:
                return
            case .searchResults:
                let rows = mergedHits
                guard selectedIndex >= 0, selectedIndex < rows.count else { return }
                await run(match: rows[selectedIndex], confirmHandler: confirmHandler)
            case .allTools:
                let rows = navigableToolDisplayRows()
                guard selectedIndex >= 0, selectedIndex < rows.count else { return }
                switch rows[selectedIndex] {
                case .action(let match):
                    await run(match: match, confirmHandler: confirmHandler)
                case .toolHeader(let tool, _):
                    toggleToolExpand(tool.id)
                case .groupHeader(let name, _, _):
                    toggleGroup(name)
                default:
                    break
                }
            }
        case .history:
            await rerunSelectedHistory(confirmHandler: confirmHandler)
        case .create:
            await creatorStart()
        }
    }

    func run(match: ActionMatch, confirmHandler: @escaping (String) -> Bool) async {
        if match.kind == .aiCreate {
            transferQueryToCreator()
            selectTab(.create)
            return
        }
        var confirmed: Bool? = nil
        if match.requiresConfirm {
            let ok = confirmHandler("确认执行 \(match.label)？")
            guard ok else { return }
            confirmed = true
        }
        onActionWillRun?()
        isRunning = true
        notify()
        defer {
            isRunning = false
            notify()
        }
        do {
            let result = try await client.run(
                tool: match.toolId,
                action: match.actionId,
                model: match.modelId,
                confirmed: confirmed,
                source: "panel"
            )
            SearchHistoryStore.push(query, into: kvStore)
            SearchHistoryStore.pushAction(
                toolId: match.toolId,
                actionId: match.actionId,
                label: match.label,
                model: match.modelId,
                into: kvStore
            )
            lastMessage = result.message
            if !result.ok {
                toast(result.message)
            }
            notify()
        } catch let IPCError.remote(msg, _) where msg.lowercased().contains("confirm") {
            let ok = confirmHandler(msg)
            guard ok else { return }
            onActionWillRun?()
            do {
                let result = try await client.run(
                    tool: match.toolId,
                    action: match.actionId,
                    model: match.modelId,
                    confirmed: true,
                    source: "panel"
                )
                lastMessage = result.message
                notify()
            } catch {
                toast(error.localizedDescription)
            }
        } catch {
            toast(error.localizedDescription)
        }
    }

    // MARK: - Create

    func setCreatorPrompt(_ text: String) {
        creatorPrompt = text
        PromptDraftStore.save(text, into: kvStore)
        notify()
    }

    func refreshCreatorBootstrap() async {
        do {
            let boot = try await client.getCreatorBootstrap()
            creatorProviders = boot.providers
            if creatorProviderId.isEmpty || !boot.providers.contains(where: { $0.id == creatorProviderId }) {
                creatorProviderId = boot.defaultProvider
            }
            if let draft = boot.draft {
                applyDraft(draft)
            }
            if creatorPrompt.isEmpty, let draft = boot.draft, !draft.prompt.isEmpty {
                creatorPrompt = draft.prompt
            }
            notify()
        } catch {
            creatorError = error.localizedDescription
            notify()
        }
    }

    func refreshCreatorDraft() async {
        do {
            if let draft = try await client.getCreatorDraft() {
                applyDraft(draft)
            }
            notify()
        } catch {
            creatorError = error.localizedDescription
            notify()
        }
    }

    private func applyDraft(_ draft: CreatorDraftView) {
        creatorDraft = draft
        liveEvents = draft.events
        creatorChatLines = CreatorChat.eventsToChatLines(draft.events)
        creatorBusy = draft.phase == .running || draft.phase == .validating
        creatorError = draft.error
        if !draft.prompt.isEmpty,
           creatorPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
           draft.phase != .idle {
            creatorPrompt = draft.prompt
            PromptDraftStore.save(creatorPrompt, into: kvStore)
        }
    }

    private func appendCreatorEventPayload(_ payload: AnyCodable) {
        guard let data = try? JSONSerialization.data(withJSONObject: payload.value, options: [.fragmentsAllowed]),
              let event = try? JSONDecoder().decode(CreatorEvent.self, from: data)
        else { return }
        liveEvents.append(event)
        creatorChatLines = CreatorChat.eventsToChatLines(liveEvents)
        notify()
    }

    func toggleCreatorDetails() {
        creatorDetailsExpanded.toggle()
        notify()
    }

    func creatorStart() async {
        let prompt = creatorPrompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !prompt.isEmpty else {
            toast("请输入创建说明")
            return
        }
        creatorBusy = true
        creatorError = nil
        creatorDetailsExpanded = false
        liveEvents = []
        creatorChatLines = []
        notify()
        do {
            let draft = try await client.creatorStart(provider: creatorProviderId, prompt: prompt)
            applyDraft(draft)
            notify()
        } catch {
            creatorBusy = false
            creatorError = error.localizedDescription
            toast(error.localizedDescription)
            notify()
        }
    }

    func creatorCancel() async {
        do {
            if let draft = try await client.creatorCancel() {
                applyDraft(draft)
            } else {
                creatorBusy = false
            }
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func finishCreator() async {
        await creatorDiscard()
        creatorPrompt = ""
        PromptDraftStore.clear(from: kvStore)
        notify()
    }

    func creatorDiscard() async {
        do {
            _ = try await client.creatorDiscard()
            creatorDraft = nil
            liveEvents = []
            creatorChatLines = []
            creatorBusy = false
            creatorError = nil
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func creatorRetry() async {
        creatorBusy = true
        notify()
        do {
            let draft = try await client.creatorRetry()
            applyDraft(draft)
            notify()
        } catch {
            creatorBusy = false
            creatorError = error.localizedDescription
            toast(error.localizedDescription)
            notify()
        }
    }

    func creatorTest(action: String? = nil) async {
        creatorBusy = true
        notify()
        do {
            let draft = try await client.creatorTest(action: action)
            applyDraft(draft)
            notify()
        } catch {
            creatorBusy = false
            toast(error.localizedDescription)
            notify()
        }
    }

    func creatorInstall(force: Bool = false) async {
        creatorBusy = true
        notify()
        do {
            let draft = try await client.creatorInstall(force: force)
            applyDraft(draft)
            toast(draft.install?.message ?? "安装成功")
            PromptDraftStore.clear(from: kvStore)
            notify()
        } catch {
            creatorBusy = false
            toast(error.localizedDescription)
            notify()
        }
    }

    /// Move the tools search query into the creator prompt (when non-empty)
    /// and clear the search field so the create view starts clean.
    private func transferQueryToCreator() {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if !q.isEmpty {
            setCreatorPrompt(query)
            query = ""
            mergedHits = []
            ghost = nil
            mode = .collapsed
            selectedIndex = 0
            PromptDraftStore.save(creatorPrompt, into: kvStore)
        } else if creatorPrompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            setCreatorPrompt(query)
        }
    }

    func jumpToTool(_ toolId: String) {
        selectTab(.tools)
        mode = .allTools
        if let idx = tools.firstIndex(where: { $0.id == toolId }) {
            toolExpand.setExpanded(tools[idx].id, true)
            // Select first action of the tool in the keyboard-navigable rows.
            let rows = navigableToolDisplayRows()
            if let i = rows.firstIndex(where: { row in
                if case .action(let m) = row { return m.toolId == toolId }
                return false
            }) {
                selectedIndex = i
            }
        }
        notify()
    }

    // MARK: - History

    func setHistoryQuery(_ q: String) {
        historyQuery = q
        _ = historyDebounce.schedule(delay: 0.25) { [weak self] gen in
            Task { @MainActor in
                guard let self, self.historyDebounce.isCurrent(gen) else { return }
                await self.runHistorySearch(q)
            }
        }
    }

    func refreshAuditTail() async {
        historyLoading = true
        notify()
        do {
            // Daemon returns the audit tail oldest→newest; show newest first.
            auditTail = Array(try await client.getAuditTail(limit: 80).reversed())
            historyError = nil
            if historyQuery.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                historyHits = []
            }
            historySelectedIndex = SpotlightKeyboard.clampSelection(
                historySelectedIndex, count: historyDisplayRows().count
            )
        } catch {
            historyError = error.localizedDescription
        }
        historyLoading = false
        notify()
    }

    private func runHistorySearch(_ q: String) async {
        let trimmed = q.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            historyHits = []
            historyProvider = "none"
            historyDegraded = false
            historyError = nil
            notify()
            return
        }
        historyLoading = true
        notify()
        do {
            let result = try await client.searchHistory(query: trimmed, limit: 50)
            historyHits = result.items
            historyProvider = result.provider
            historyDegraded = result.degraded
            historyError = nil
            historySelectedIndex = 0
        } catch {
            historyError = error.localizedDescription
        }
        historyLoading = false
        notify()
    }

    func historyDisplayRows() -> [HistoryListItem] {
        let trimmed = historyQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return auditTail.map { .audit($0, title: historyTitle(for: $0)) }
        }
        return historyHits.map { .hit($0) }
    }

    /// Friendly "工具名称 · 动作名称" for a raw audit record, falling back to
    /// raw ids when the tool/action no longer exists.
    private func historyTitle(for r: AuditRecord) -> String {
        let tool: ToolView? = tools.first(where: { $0.id == r.toolId })
        let toolName: String
        if let tool, !tool.name.isEmpty {
            toolName = tool.name
        } else if r.toolId == "creator" {
            toolName = "AI 创建工具"
        } else {
            toolName = r.toolId
        }
        if let action = tool?.actions.first(where: { $0.id == r.actionId }), !action.label.isEmpty {
            return "\(toolName) · \(action.label)"
        }
        let actionTitle: String
        switch r.actionId {
        case "start_generate": actionTitle = "生成草稿"
        case "creator_install": actionTitle = "安装"
        case "creator_test": actionTitle = "测试"
        default: actionTitle = r.actionId
        }
        return "\(toolName) · \(actionTitle)"
    }

    func rerunSelectedHistory(confirmHandler: @escaping (String) -> Bool) async {
        let rows = historyDisplayRows()
        guard historySelectedIndex >= 0, historySelectedIndex < rows.count else { return }
        let item = rows[historySelectedIndex]
        let toolId: String
        let actionId: String
        let model: String?
        let label: String
        let requires: Bool
        switch item {
        case .audit(let r, _):
            toolId = r.toolId
            actionId = r.actionId
            model = r.model
            label = "\(r.toolId) · \(r.actionId)"
            requires = r.requiresConfirm
        case .hit(let h):
            toolId = h.toolId
            actionId = h.actionId
            model = h.model
            label = h.actionLabel ?? h.actionId
            requires = false
        }
        var confirmed: Bool? = nil
        if requires {
            guard confirmHandler("确认重新执行 \(label)？") else { return }
            confirmed = true
        } else {
            guard confirmHandler("重新执行 \(label)？") else { return }
        }
        onActionWillRun?()
        isRunning = true
        notify()
        defer { isRunning = false; notify() }
        do {
            let result = try await client.run(
                tool: toolId,
                action: actionId,
                model: model,
                confirmed: confirmed,
                source: "panel"
            )
            lastMessage = result.message
            await refreshAuditTail()
        } catch {
            toast(error.localizedDescription)
        }
    }

    // MARK: - Helpers

    func toast(_ message: String) {
        toastMessage = message
        lastMessage = message
        notify()
    }

    func clearToast() {
        toastMessage = nil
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

enum HistoryListItem: Equatable {
    case audit(AuditRecord, title: String)
    case hit(HistoryHit)
}
