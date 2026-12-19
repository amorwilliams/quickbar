import AppKit
import Foundation
import QuickbarKit

enum SpotlightTab: Int {
    case tools = 0
    case chat = 1
    case automation = 2
    case create = 3
    case history = 4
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
    /// Tools list selection; `-1` means none (search results default).
    private(set) var selectedIndex: Int = -1
    private(set) var emptyPlaceholder: String = "输入以搜索动作"
    private(set) var lastMessage: String?
    private(set) var toastMessage: String?
    /// In-panel event-stream banner (disconnect / reconnect). Nil when hidden.
    private(set) var eventStreamBanner: String?
    private var eventStreamBannerMachine = EventStreamBannerMachine()
    private var eventStreamBannerHideTask: Task<Void, Never>?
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
    private(set) var creatorTrialEnabled = CreatorCreateFlowLogic.trialToggleDefault
    private(set) var creatorTrialOutcome: CreatorCreateFlowLogic.TrialOutcome?
    private(set) var creatorTrialSkipHint: String?
    private(set) var creatorTrialNeedsConfirm = false
    private(set) var creatorTrialFullOutputVisible = false
    private(set) var creatorFixRetryHint: String?
    private(set) var creatorGenerateMachine = CreatorGenerateMachine()
    private var creatorFixRetryGate = CreatorFixRetryGate()
    private var creatorGenerateWatchTask: Task<Void, Never>?

    // History tab
    private(set) var historyQuery: String = ""
    private(set) var auditTail: [AuditRecord] = []
    private(set) var historyHits: [HistoryHit] = []
    private(set) var historyProvider: String = "none"
    private(set) var historyDegraded = false
    private(set) var historyError: String?
    private(set) var historyLoading = false
    private(set) var historySelectedIndex: Int = 0
    /// Default stays on 操作历史 so existing history-tab behavior is unchanged.
    private(set) var historySegment: HistoryPaneSegment = .operations
    /// Local status / time / tool filters. Retained when switching to 聊天记录.
    private(set) var historyFilters = HistoryFilterLogic.State()
    private(set) var chatHistoryQuery: String = ""
    private(set) var chatRecentSessions: [ChatSessionSummaryView] = []
    private(set) var chatSearchHits: [ChatSearchHit] = []
    private(set) var chatHistoryError: String?
    private(set) var chatHistoryLoading = false
    private(set) var chatHistorySelectedIndex: Int = 0

    // Chat tab
    private let chatClient = ChatClient()
    private(set) var chatSessionId: String?
    private(set) var chatTitle: String = "新聊天"
    private(set) var chatModel: String = ""
    private(set) var chatLocality: String = "本地"
    private(set) var chatMessages: [ChatMessageView] = []
    private(set) var chatItems: [ChatEventItemView] = []
    private(set) var chatStreaming = false
    private(set) var chatStatus: String?
    /// Populated from Splash/Ollama `/v1/models` (and splash discover); never hardcodes local/default.
    private(set) var chatModels: [String] = []
    /// Last message / session activity time used for the 30-minute idle split.
    private var chatSessionLastActivityAt: UInt64 = 0
    /// Actionable inline error (item 14); shown in transcript area with recovery buttons.
    private(set) var chatError: ChatErrorPresentation?
    private(set) var chatSplashRunning: Bool?
    private(set) var chatOllamaRunning: Bool?
    private(set) var chatRecoveryBusy = false
    /// Bumped when the model popup should become first responder ("切换模型").
    private(set) var chatFocusModelPickerToken: UInt64 = 0
    /// Cached `chat_context` system prompt for Pi `--append-system-prompt`.
    private(set) var chatContextPrompt: String = ChatContextView.fallbackSystemPrompt
    /// Current session reasoning effort (legacy sessions fall back to chat-module default).
    private(set) var chatEffort: String = "default"
    /// Settings default effort for new sessions / legacy fallback. Not session state.
    private var chatDefaultEffort: String = "default"
    private var chatContextLoaded = false

    // Automation tab
    private(set) var automations: [AutomationView] = []
    private(set) var automationSelectedIndex: Int = 0
    private(set) var automationDraftJSON: String?
    private(set) var automationDraftPayload: [String: Any]?
    private(set) var automationDraftSummary: AutomationDraftSummary?
    /// When editing an existing automation, its id (create uses overwrite).
    private(set) var automationEditingId: String?
    private(set) var automationLatestRuns: [String: AutomationLatestRunSummary] = [:]
    private(set) var automationRunsDetail: [AutomationRunView] = []
    private(set) var automationRunsDetailId: String?
    /// Run highlighted when opening details from a notification click.
    private(set) var automationRunsFocusRunId: String?
    private(set) var automationStatus: String?
    private(set) var automationBusy = false
    /// Capability id currently being confirmed; disables the matching button.
    private(set) var automationConfirmingCapabilityId: String?
    /// Chinese confirm error shown on the run-detail panel.
    private(set) var automationConfirmError: String?
    /// After a confirm failure, offer the existing rerun path.
    private(set) var automationConfirmShowRerun = false
    /// In-flight stop state keyed by run id.
    private(set) var automationCancelMachines: [String: AutomationCancelRunMachine] = [:]
    /// Newly cloned row id; cleared after a short highlight.
    private(set) var automationHighlightedId: String?
    private var automationHighlightClearWork: DispatchWorkItem?
    /// Shown in-tab when Enter on automation was not classified as create.
    private(set) var automationChatHint: String?
    /// Event id paired with the current automation chat hint (for sticky dismissal).
    private(set) var automationChatHintEventId: String?
    /// Event id for the current inline draft (dismiss stays dismissed until a new draft).
    private(set) var automationDraftEventId: String?
    private(set) var lastIntent: IntentRoute?
    /// Bumped on each natural-language automation submit to drop stale responses.
    private var automationSubmitGeneration: UInt64 = 0
    /// Sticky dismissal for strips/panels/banners across tab switches and refresh.
    private(set) var panelDismissal = PanelDismissalState()

    func setSelectedIndex(_ index: Int) {
        let count = toolSelectionCount()
        if mode == .searchResults {
            selectedIndex = SpotlightKeyboard.clampSelectionAllowingNone(index, count: count)
        } else {
            selectedIndex = SpotlightKeyboard.clampSelection(index, count: max(count, 1))
        }
    }

    func shouldShowToolsSelectionHint() -> Bool {
        let toolsMode: String
        switch mode {
        case .collapsed: toolsMode = "collapsed"
        case .searchResults: toolsMode = "results"
        case .allTools: toolsMode = "full"
        }
        let base = SpotlightHeight.shouldShowToolsSelectionHint(
            tabIsTools: tab == .tools,
            toolsMode: toolsMode,
            searchHitCount: mode == .searchResults ? mergedHits.count : 0,
            selectedIndex: selectedIndex
        )
        guard base else { return false }
        let eventId = PanelDismissalState.toolsHintEventId(query: query, mode: toolsMode)
        return panelDismissal.isVisible(kind: .toolsSelectionHint, eventId: eventId)
    }

    func dismissToolsSelectionHint() {
        let toolsMode: String
        switch mode {
        case .collapsed: toolsMode = "collapsed"
        case .searchResults: toolsMode = "results"
        case .allTools: toolsMode = "full"
        }
        let eventId = PanelDismissalState.toolsHintEventId(query: query, mode: toolsMode)
        panelDismissal.dismiss(.toolsSelectionHint, eventId: eventId)
        notify()
    }

    /// Hint text after sticky dismissal is applied (nil when dismissed or absent).
    var visibleAutomationChatHint: String? {
        guard let hint = automationChatHint, let eventId = automationChatHintEventId else { return nil }
        return panelDismissal.isVisible(kind: .automationChatHint, eventId: eventId) ? hint : nil
    }

    /// Draft summary after sticky dismissal (nil when dismissed or absent).
    var visibleAutomationDraftSummary: AutomationDraftSummary? {
        guard let draft = automationDraftSummary else { return nil }
        let eventId = automationDraftEventId
            ?? PanelDismissalState.automationDraftEventId(
                editingId: automationEditingId,
                name: draft.name,
                prompt: draft.prompt
            )
        return panelDismissal.isVisible(kind: .automationDraft, eventId: eventId) ? draft : nil
    }

    /// Runs-detail automation id after sticky dismissal.
    var visibleAutomationRunsDetailId: String? {
        guard let id = automationRunsDetailId else { return nil }
        let eventId = PanelDismissalState.automationRunsEventId(id)
        return panelDismissal.isVisible(kind: .automationRunsDetail, eventId: eventId) ? id : nil
    }

    var visibleChatError: ChatErrorPresentation? {
        guard let error = chatError else { return nil }
        let eventId = PanelDismissalState.chatErrorEventId(title: error.title, detail: error.detail)
        return panelDismissal.isVisible(kind: .chatErrorBanner, eventId: eventId) ? error : nil
    }

    var visibleCreatorError: String? {
        guard let error = creatorError, !error.isEmpty else { return nil }
        let eventId = PanelDismissalState.createErrorEventId(error)
        return panelDismissal.isVisible(kind: .createErrorBanner, eventId: eventId) ? error : nil
    }

    func shouldShowChatSuggestions(for messageId: String) -> Bool {
        let eventId = PanelDismissalState.chatSuggestionEventId(messageId: messageId)
        return panelDismissal.isVisible(kind: .chatSuggestedActions, eventId: eventId)
    }

    func dismissChatSuggestions(messageId: String) {
        let eventId = PanelDismissalState.chatSuggestionEventId(messageId: messageId)
        panelDismissal.dismiss(.chatSuggestedActions, eventId: eventId)
        notify()
    }

    func setHistorySelectedIndex(_ index: Int) {
        if historySegment == .chats {
            chatHistorySelectedIndex = SpotlightKeyboard.clampSelection(
                index, count: max(chatHistoryRows().count, 1)
            )
        } else {
            historySelectedIndex = SpotlightKeyboard.clampSelection(index, count: max(historyDisplayRows().count, 1))
        }
        notify()
    }

    func isChatHistorySearchActive() -> Bool {
        tab == .history && historySegment == .chats
    }

    /// Arrow keys should keep moving the visible list when a row is selected.
    func hasSelectedListItemForArrows() -> Bool {
        switch tab {
        case .tools:
            return selectedIndex >= 0
        case .history:
            return historyPaneRowCount() > 0
        case .automation:
            return !automations.isEmpty
        case .chat, .create:
            return false
        }
    }

    /// Prompt-history recall applies to the main search field, not list filters.
    func allowsInputHistoryBrowse() -> Bool {
        if isChatHistorySearchActive() { return false }
        if tab == .create { return false }
        if tab == .history { return false }
        return true
    }

    func historyPaneSelectedIndex() -> Int {
        historySegment == .chats ? chatHistorySelectedIndex : historySelectedIndex
    }

    func historyPaneRowCount() -> Int {
        historySegment == .chats ? chatHistoryRows().count : historyDisplayRows().count
    }

    func chatHistoryRows() -> [ChatHistoryRow] {
        ChatHistoryLogic.rows(from: chatHistoryListState())
    }

    func chatHistoryListState() -> ChatHistoryListState {
        ChatHistoryLogic.listState(
            query: chatHistoryQuery,
            searchHits: chatSearchHits,
            recentSessions: chatRecentSessions
        )
    }

    func chatHistoryEmptyCopy() -> String? {
        ChatHistoryLogic.emptyCopy(for: chatHistoryListState())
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
    private var chatHistoryDebounce = DebouncedSearch()
    private var chatHistorySearchTask: Task<Void, Never>?
    private var liveEvents: [CreatorEvent] = []
    private var visibleHeight: CGFloat = 900

    init(client: IPCClient, store: KeyValueStore = UserDefaults.standard) {
        self.client = client
        self.kvStore = store
        self.groupCollapse = GroupCollapseStore(store: store)
        self.toolExpand = ToolExpandStore(store: store)
        self.creatorPrompt = PromptDraftStore.load(from: store)
        self.creatorTrialEnabled = CreatorTrialToggleStore.load(from: store)
    }

    func setVisibleHeight(_ h: CGFloat) {
        visibleHeight = max(h, 400)
    }

    /// Clear tools search UI to the settled empty/collapsed state used for hide + fresh show.
    /// Does not touch creator prompt draft. Silent: no `onChange` (caller renders once).
    func resetToolsSessionForShow() {
        searchTask?.cancel()
        suggestTask?.cancel()
        suggestDebounce.cancel()
        query = ""
        mergedHits = []
        ghost = nil
        selectedIndex = -1
        mode = .collapsed
        emptyPlaceholder = "输入以搜索动作"
    }

    /// Prepare tab + empty tools session before the panel is ordered front.
    /// Does not paint: `SpotlightPanelController.show` renders once after the frame is set.
    func prepareForShow(tab: SpotlightTab) {
        resetToolsSessionForShow()
        selectTab(tab, notifyChange: SpotlightPanelLogic.paintsDuringPrepareForShow)
    }

    func bootstrap() async {
        await refreshAll()
        await refreshCreatorBootstrap()
        await refreshAuditTail()
        await refreshChatModels()
        do {
            theme = try await client.themeGet()
            opacityPercent = try await client.spotlightOpacityGet()
        } catch {
            // defaults
        }
        notify()
    }

    /// Discover agent chat models from settings (Pi catalog); default follows `default_llm_model`.
    func refreshChatModels() async {
        var labels: [String] = []
        var settingsDefault: String?
        if let view = try? await client.getDefaultLlmModel() {
            labels = view.models.map(\.id).filter { !$0.isEmpty }
            settingsDefault = view.effective
            if let configured = Optional(view.configured),
               !configured.isEmpty,
               !ChatClient.isPlaceholderModel(configured),
               labels.contains(configured)
            {
                settingsDefault = configured
            } else if let effective = view.effective, !effective.isEmpty {
                settingsDefault = effective
            }
        }
        chatModels = ChatErrorMapper.usableModels(labels)
        let needsDefault = chatModel.isEmpty
            || ChatClient.isPlaceholderModel(chatModel)
            || (!chatModels.isEmpty && !chatModels.contains(chatModel))
        if needsDefault {
            if let pref = settingsDefault, chatModels.contains(pref) {
                chatModel = pref
            } else if let first = chatModels.first {
                chatModel = first
            } else {
                chatModel = ""
            }
        }
        let route = ChatClient.resolveRoute(model: chatModel)
        chatLocality = route.locality
        await refreshChatRuntimeStatus()
        notify()
    }

    /// Probe Splash/Ollama without blocking the UI thread long.
    func refreshChatRuntimeStatus() async {
        if let st = try? await client.status(tool: "splash") {
            chatSplashRunning = st.kind == .running
        } else {
            chatSplashRunning = (try? await chatClient.listModels(provider: .splash, timeout: 0.8)) != nil
        }
        chatOllamaRunning = (try? await chatClient.listModels(provider: .ollama, timeout: 0.8)) != nil
        notify()
    }

    var chatProviderHeaderStatus: String {
        let route = ChatClient.resolveRoute(model: chatModel)
        return ChatErrorMapper.headerStatus(
            provider: route.provider,
            splashRunning: chatSplashRunning,
            ollamaRunning: chatOllamaRunning,
            modelCount: chatModels.count
        )
    }

    func clearChatError() {
        guard chatError != nil else { return }
        chatError = nil
        panelDismissal.clear(.chatErrorBanner)
        notify()
    }

    func dismissChatErrorBanner() {
        guard let error = chatError else { return }
        let eventId = PanelDismissalState.chatErrorEventId(title: error.title, detail: error.detail)
        panelDismissal.dismiss(.chatErrorBanner, eventId: eventId)
        notify()
    }

    func presentChatError(_ presentation: ChatErrorPresentation) {
        chatError = presentation
        chatStatus = presentation.title
        // New error event replaces any prior dismissal for a different message.
        notify()
    }

    func dismissCreateErrorBanner() {
        guard let error = creatorError, !error.isEmpty else { return }
        let eventId = PanelDismissalState.createErrorEventId(error)
        panelDismissal.dismiss(.createErrorBanner, eventId: eventId)
        notify()
    }

    func handleChatRecovery(_ action: ChatRecoveryAction) async {
        switch action {
        case .retry:
            clearChatError()
            await retryLastChat()
        case .switchModel:
            chatFocusModelPickerToken &+= 1
            notify()
        case .redetect:
            await redetectChatProviders()
        case .startSplash:
            await startSplashForChat()
        case .startOllama:
            await startOllamaForChat()
        }
    }

    func redetectChatProviders() async {
        guard !chatRecoveryBusy else { return }
        chatRecoveryBusy = true
        chatStatus = "正在重新检测…"
        notify()
        defer { chatRecoveryBusy = false; notify() }
        await refreshChatModels()
        if chatModels.isEmpty {
            let provider = ChatClient.resolve(model: chatModel).0
            presentChatError(
                ChatErrorMapper.map(
                    message: "未发现本地聊天模型",
                    provider: provider,
                    model: chatModel
                )
            )
        } else {
            clearChatError()
            chatStatus = chatProviderHeaderStatus
            toast("已重新检测：\(chatModels.count) 个模型")
        }
    }

    func startSplashForChat() async {
        guard !chatRecoveryBusy else { return }
        chatRecoveryBusy = true
        chatStatus = "正在启动 Splash…"
        notify()
        defer { chatRecoveryBusy = false; notify() }
        do {
            _ = try await client.run(
                tool: "splash",
                action: "start",
                confirmed: true,
                source: "panel"
            )
            // Wait briefly for the OpenAI-compatible endpoint.
            for _ in 0..<8 {
                if (try? await chatClient.listModels(provider: .splash, timeout: 1.0)) != nil {
                    break
                }
                try? await Task.sleep(nanoseconds: 400_000_000)
            }
            await refreshChatModels()
            if chatSplashRunning == true {
                clearChatError()
                chatStatus = "Splash 已启动 · 可点重试继续"
                toast("Splash 已启动")
            } else {
                presentChatError(
                    ChatErrorMapper.map(
                        message: "Splash 未启动",
                        provider: .splash,
                        model: chatModel
                    )
                )
            }
        } catch {
            presentChatError(
                ChatErrorMapper.map(error: error, provider: .splash, model: chatModel)
            )
        }
    }

    func startOllamaForChat() async {
        guard !chatRecoveryBusy else { return }
        chatRecoveryBusy = true
        chatStatus = "正在启动 Ollama…"
        notify()
        defer { chatRecoveryBusy = false; notify() }
        // refresh_semantic_settings → ensure_running (existing daemon path).
        if let view = try? await client.refreshSemanticSettings() {
            chatOllamaRunning = view.ollamaRunning
            if !view.ollamaBinaryFound {
                presentChatError(
                    ChatErrorPresentation(
                        kind: .ollamaNotRunning,
                        detail: "未找到 Ollama，请先安装 Ollama 应用后再点启动。",
                        provider: "ollama",
                        model: chatModel
                    )
                )
                return
            }
            if view.ollamaRunning {
                await refreshChatModels()
                clearChatError()
                chatStatus = "Ollama 已启动 · 可点重试继续"
                toast("Ollama 已启动")
                return
            }
            let detail = view.ollamaDetail ?? view.detail ?? "Ollama 未能自动启动，请手动打开 Ollama 应用。"
            presentChatError(
                ChatErrorPresentation(
                    kind: .ollamaNotRunning,
                    detail: detail,
                    provider: "ollama",
                    model: chatModel
                )
            )
            return
        }
        // Fallback: try opening the app bundle.
        let appURL = URL(fileURLWithPath: "/Applications/Ollama.app")
        if FileManager.default.fileExists(atPath: appURL.path) {
            NSWorkspace.shared.open(appURL)
            for _ in 0..<10 {
                if (try? await chatClient.listModels(provider: .ollama, timeout: 1.0)) != nil {
                    await refreshChatModels()
                    clearChatError()
                    chatStatus = "Ollama 已启动 · 可点重试继续"
                    toast("Ollama 已启动")
                    return
                }
                try? await Task.sleep(nanoseconds: 500_000_000)
            }
        }
        presentChatError(
            ChatErrorPresentation(
                kind: .ollamaNotRunning,
                detail: "无法自动启动 Ollama，请手动打开应用后点「重新检测」。",
                provider: "ollama",
                model: chatModel
            )
        )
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

    /// Drive the disconnect / reconnect banner from `EventStream` phases.
    func handleEventStreamConnection(_ phase: EventStreamConnectionPhase) {
        eventStreamBannerHideTask?.cancel()
        eventStreamBannerHideTask = nil
        eventStreamBannerMachine.apply(connection: phase)
        eventStreamBanner = eventStreamBannerMachine.message
        notify()
        if eventStreamBannerMachine.phase == .connected,
           let duration = eventStreamBannerMachine.visibleDuration
        {
            eventStreamBannerHideTask = Task { @MainActor [weak self] in
                let nanos = UInt64(duration * 1_000_000_000)
                try? await Task.sleep(nanoseconds: nanos)
                guard !Task.isCancelled, let self else { return }
                self.eventStreamBannerMachine.handle(.flashElapsed)
                self.eventStreamBanner = self.eventStreamBannerMachine.message
                self.notify()
            }
        }
    }

    /// After resubscribe: refresh automations + chat run status. Keep a live transcript.
    func refreshAfterEventStreamReconnect() async {
        await refreshAll()
        await refreshAutomations()
        await refreshChatRuntimeStatus()
        if EventStreamRefreshLogic.shouldReplaceChatTranscript(streaming: chatStreaming) {
            await refreshChatModels()
            if let sessionId = chatSessionId {
                await refreshChatShowQuietly(sessionId: sessionId)
            } else if !chatStreaming {
                chatStatus = chatProviderHeaderStatus
                notify()
            }
        } else {
            // Streaming: only status fields, leave chatMessages / chatItems alone.
            if chatStatus == nil || chatStatus?.isEmpty == true {
                chatStatus = "生成中…"
            }
            notify()
        }
        if let detailId = automationRunsDetailId {
            await loadAutomationRunsQuietly(id: detailId)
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
        case "automation-run-started":
            Task { await refreshAutomationLatestRuns() }
        case "automation-run-finished":
            Task { await refreshAutomations() }
        case "creator-changed":
            Task { await refreshCreatorDraft() }
        case "creator-event":
            if let payload = frame.payload {
                appendCreatorEventPayload(payload)
            }
        case "prefs-changed", "theme-changed", "spotlight-opacity-changed", "ai-suggestions-changed",
             "default-llm-model-changed":
            Task {
                theme = try? await client.themeGet()
                opacityPercent = (try? await client.spotlightOpacityGet()) ?? opacityPercent
                await refreshChatModels()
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
            selectedIndex = -1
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
        // Search results never auto-select a row (local / AI suggest / create / automation).
        selectedIndex = -1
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
            if mode == .searchResults {
                selectedIndex = SpotlightKeyboard.moveSelectionAllowingNone(
                    current: selectedIndex, delta: delta, count: count
                )
            } else {
                selectedIndex = SpotlightKeyboard.moveSelection(
                    current: max(selectedIndex, 0), delta: delta, count: max(count, 1)
                )
            }
        case .history:
            if historySegment == .chats {
                let count = chatHistoryRows().count
                chatHistorySelectedIndex = SpotlightKeyboard.moveSelection(
                    current: chatHistorySelectedIndex, delta: delta, count: count
                )
            } else {
                let count = historyDisplayRows().count
                historySelectedIndex = SpotlightKeyboard.moveSelection(
                    current: historySelectedIndex, delta: delta, count: count
                )
            }
        case .automation:
            let count = max(automations.count, 1)
            automationSelectedIndex = SpotlightKeyboard.moveSelection(
                current: automationSelectedIndex, delta: delta, count: count
            )
        case .create, .chat:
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
        if tab == .chat {
            if chatStreaming {
                stopChat()
            } else {
                selectTab(.tools)
            }
            return .collapse
        }
        if tab == .automation {
            switch AutomationEscLogic.automationTabAction(
                runsDetailOpen: automationRunsDetailId != nil,
                draftOpen: automationDraftSummary != nil
            ) {
            case .dismissRunsDetail:
                dismissAutomationRunsDetail()
                return .clear
            case .discardDraft:
                discardAutomationDraft()
                return .clear
            case .leaveAutomationTab:
                selectTab(.tools)
                return .collapse
            }
        }
        if tab == .history {
            if historySegment == .chats {
                if !ChatHistoryLogic.isBlankQuery(chatHistoryQuery) {
                    chatHistoryQuery = ""
                    chatSearchHits = []
                    chatHistoryError = nil
                    chatHistorySelectedIndex = 0
                    chatHistoryDebounce.cancel()
                    chatHistorySearchTask?.cancel()
                    notify()
                    Task { await refreshChatRecentSessions() }
                } else {
                    selectTab(.tools)
                }
                return .collapse
            }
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
            selectedIndex = -1
            notify()
            return .clear
        }
        return .hide
    }

    func selectTab(_ index: Int) {
        selectTab(SpotlightTab(rawValue: index) ?? .tools)
    }

    func selectTab(_ tab: SpotlightTab, notifyChange: Bool = true) {
        // Leaving automation: sticky-close the runs/log panel so it does not revive on return.
        let remainingRunsId = PanelDismissalState.applyRunsDetailDismissOnTabChange(
            fromAutomation: self.tab == .automation,
            toAutomation: tab == .automation,
            openRunsDetailId: automationRunsDetailId,
            state: &panelDismissal
        )
        if remainingRunsId == nil, automationRunsDetailId != nil {
            automationRunsDetailId = nil
            automationRunsDetail = []
            automationRunsFocusRunId = nil
        }
        self.tab = tab
        if tab == .history {
            historySegment = .operations
            Task { await refreshAuditTail() }
        }
        if tab == .create {
            Task { await refreshCreatorBootstrap() }
        }
        if tab == .chat {
            Task {
                await refreshChatRuntimeStatus()
                await ensureChatSession()
            }
        }
        if tab == .automation {
            Task { await refreshAutomations() }
        }
        if notifyChange {
            notify()
        }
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
                if collapsed { toggleGroup(name) }
            } else if !collapsed {
                toggleGroup(name)
            }
        case .toolHeader(let tool, let expanded):
            if delta > 0 {
                if !expanded { toggleToolExpand(tool.id) }
            } else if expanded {
                toggleToolExpand(tool.id)
            } else {
                // Already collapsed: ← closes the enclosing group next, so a
                // quick ← ← gets back to the group list.
                collapseEnclosingGroup(rows: rows)
            }
        case .action:
            // ← collapses one level at a time: the tool that owns this action
            // first, then (on the next ←) the group around it.
            if delta < 0 {
                if let toolIndex = ToolGroupCollapse.parentToolIndex(
                    rows: rows,
                    selectedIndex: selectedIndex
                ), case .toolHeader(let tool, let expanded) = rows[toolIndex] {
                    if expanded { toggleToolExpand(tool.id) }
                    selectedIndex = toolIndex
                    notify()
                } else {
                    collapseEnclosingGroup(rows: rows)
                }
            }
        default:
            return
        }
    }

    /// Collapse the group that owns the current selection (← inside a group).
    private func collapseEnclosingGroup(rows: [SpotlightRowKind]) {
        guard let header = ToolGroupCollapse.parentGroupIndex(
            rows: rows,
            selectedIndex: selectedIndex
        ) else { return }
        guard case .groupHeader(let name, let collapsed, _) = rows[header], !collapsed else {
            return
        }
        toggleGroup(name)
        selectedIndex = header
        notify()
    }

    func toggleGroup(_ name: String) {
        guard tab == .tools, mode == .allTools else {
            groupCollapse.toggle(name)
            notify()
            return
        }
        let before = navigableToolDisplayRows()
        groupCollapse.toggle(name)
        let after = navigableToolDisplayRows()
        selectedIndex = ToolListSelectionPreservation.selectionAfterGroupToggle(
            beforeRows: before,
            afterRows: after,
            selectedIndex: selectedIndex,
            toggledGroup: name
        )
        notify()
    }

    func toggleToolExpand(_ toolId: String) {
        guard tab == .tools, mode == .allTools else {
            toolExpand.toggle(toolId)
            notify()
            return
        }
        let before = navigableToolDisplayRows()
        toolExpand.toggle(toolId)
        let after = navigableToolDisplayRows()
        selectedIndex = ToolListSelectionPreservation.selectionAfterToolToggle(
            beforeRows: before,
            afterRows: after,
            selectedIndex: selectedIndex,
            toggledToolId: toolId
        )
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

    /// Tools chrome key after empty-query override (stale expanded mode must not paint).
    func effectiveToolsModeKey() -> String {
        let stored: String
        switch mode {
        case .collapsed: stored = "collapsed"
        case .searchResults: stored = "results"
        case .allTools: stored = "full"
        }
        let queryEmpty = query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return SpotlightPanelLogic.effectiveToolsModeForPaint(
            queryIsEmpty: queryEmpty,
            storedMode: stored
        )
    }

    func toolDisplayRows() -> [SpotlightRowKind] {
        // Empty query → never paint a results/tools list (even if mode was left expanded).
        if !SpotlightPanelLogic.shouldPaintToolsResultsList(
            queryIsEmpty: query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        ) {
            return []
        }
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
            let modeKey = effectiveToolsModeKey()
            let rows = toolDisplayRows()
            let list: CGFloat
            if modeKey == "collapsed" {
                list = 0
            } else {
                list = SpotlightHeight.listContentHeight(rows: rows)
            }
            let base = SpotlightHeight.toolsHeight(
                mode: modeKey,
                listContentHeight: list,
                visibleHeight: visibleHeight
            )
            if shouldShowToolsSelectionHint() {
                return base + SpotlightHeight.toolsSelectionHintHeight
            }
            return base
        case .create:
            let testLines = creatorDraft?.test?.message
                .split(whereSeparator: { $0.isNewline }).count ?? 0
            var extraResult = CGFloat(max(0, min(testLines - 1, 5))) * 15
            if creatorTrialOutcome != nil || creatorTrialSkipHint != nil {
                extraResult += 56
                if creatorTrialFullOutputVisible { extraResult += 48 }
            }
            return SpotlightHeight.createHeight(
                chatLines: creatorChatLines.count,
                phase: CreatorChat.uiPhase(for: creatorDraft),
                detailsExpanded: creatorDetailsExpanded,
                extraResultHeight: extraResult,
                visibleHeight: visibleHeight
            )
        case .history:
            return SpotlightHeight.historyHeight(
                rowCount: historyPaneRowCount(),
                visibleHeight: visibleHeight
            )
        case .chat:
            return SpotlightHeight.chatHeight(
                messageCount: ChatEventLog.visibleRows(from: chatItems.isEmpty
                    ? ChatEventLog.items(fromMessages: chatMessages)
                    : chatItems).count,
                visibleHeight: visibleHeight
            )
        case .automation:
            return SpotlightHeight.automationHeight(
                rowCount: automations.count,
                hasDraftConfirm: visibleAutomationDraftSummary != nil,
                hasChatHint: visibleAutomationChatHint != nil,
                visibleHeight: visibleHeight
            )
        }
    }

    // MARK: - Run

    func runSelected(confirmHandler: @escaping (DangerCopy.Request) -> Bool) async {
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
        case .chat, .automation:
            break
        }
    }

    func run(match: ActionMatch, confirmHandler: @escaping (DangerCopy.Request) -> Bool) async {
        if match.kind == .aiCreate {
            transferQueryToCreator()
            selectTab(.create)
            return
        }
        if match.kind == .automationCreate {
            let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
            selectTab(.automation)
            guard !q.isEmpty else { return }
            automationSubmitGeneration += 1
            let gen = automationSubmitGeneration
            beginAutomationDraftThinking()
            await draftAutomation(from: q, generation: gen)
            return
        }
        var confirmed: Bool? = nil
        if match.requiresConfirm {
            let ok = confirmHandler(dangerRequest(for: match))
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
            let ok = confirmHandler(dangerRequest(for: match))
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

    private func dangerRequest(for match: ActionMatch) -> DangerCopy.Request {
        dangerRequest(toolId: match.toolId, actionId: match.actionId, label: match.label)
    }

    private func dangerRequest(toolId: String, actionId: String, label: String) -> DangerCopy.Request {
        let permissions = tools.first(where: { $0.id == toolId })?.permissions ?? []
        return DangerCopy.request(
            toolId: toolId,
            actionId: actionId,
            permissions: permissions,
            actionLabel: label
        )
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
        switch draft.phase {
        case .running, .validating:
            if creatorGenerateMachine.phase != .generating && creatorGenerateMachine.phase != .cancelling {
                creatorGenerateMachine.start(now: Date().timeIntervalSince1970)
                startCreatorGenerateWatch()
            }
        case .ready, .installed:
            if creatorGenerateMachine.phase == .generating || creatorGenerateMachine.phase == .cancelling {
                creatorGenerateMachine.succeed()
                stopCreatorGenerateWatch()
            }
        case .failed:
            if creatorGenerateMachine.phase == .generating || creatorGenerateMachine.phase == .cancelling {
                creatorGenerateMachine.fail(draft.error ?? "生成失败")
                stopCreatorGenerateWatch()
            }
        case .idle, .discarded:
            break
        }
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

    func setCreatorTrialEnabled(_ enabled: Bool) {
        creatorTrialEnabled = enabled
        CreatorTrialToggleStore.save(enabled, into: kvStore)
        notify()
    }

    func toggleCreatorTrialFullOutput() {
        creatorTrialFullOutputVisible.toggle()
        notify()
    }

    func creatorGeneratingStatusText(now: TimeInterval = Date().timeIntervalSince1970) -> String {
        CreatorCreateFlowLogic.generatingStatus(
            elapsed: creatorGenerateMachine.elapsed(now: now),
            phase: creatorGenerateMachine.phase
        )
    }

    func creatorStart() async {
        let prompt = creatorPrompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !prompt.isEmpty else {
            toast("请输入创建说明")
            return
        }
        creatorFixRetryGate.reset()
        creatorFixRetryHint = nil
        await startCreatorGeneration(prompt: prompt, retryErrors: nil)
    }

    func creatorFixRetry() async {
        let decision = creatorFixRetryGate.request()
        creatorFixRetryHint = decision.hint
        guard decision.allowed else {
            toast(decision.hint)
            notify()
            return
        }
        let prompt = creatorPrompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !prompt.isEmpty else {
            toast("请输入创建说明")
            return
        }
        let payload: String
        if let outcome = creatorTrialOutcome {
            payload = CreatorCreateFlowLogic.retryErrorsPayload(from: outcome)
        } else {
            payload = creatorDraft?.test?.error ?? creatorDraft?.test?.message ?? creatorError ?? ""
        }
        toast(CreatorCreateFlowLogic.regeneratingHint)
        await startCreatorGeneration(prompt: prompt, retryErrors: payload)
    }

    private func startCreatorGeneration(prompt: String, retryErrors: String?) async {
        creatorBusy = true
        creatorError = nil
        resetCreatorTrialState()
        panelDismissal.clear(.createErrorBanner)
        creatorDetailsExpanded = false
        liveEvents = []
        creatorChatLines = []
        creatorGenerateMachine.start(now: Date().timeIntervalSince1970)
        startCreatorGenerateWatch()
        notify()
        do {
            let draft = try await client.creatorStart(
                provider: creatorProviderId,
                prompt: prompt,
                retryErrors: retryErrors
            )
            applyDraft(draft)
            notify()
        } catch {
            creatorBusy = false
            creatorGenerateMachine.fail(error.localizedDescription)
            stopCreatorGenerateWatch()
            creatorError = error.localizedDescription
            toast(error.localizedDescription)
            notify()
        }
    }

    func creatorCancel() async {
        _ = creatorGenerateMachine.requestCancel()
        notify()
        do {
            if let draft = try await client.creatorCancel() {
                applyDraft(draft)
            } else {
                creatorBusy = false
            }
            creatorGenerateMachine.cancelCompleted()
            stopCreatorGenerateWatch()
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func finishCreator() async {
        await createAnotherTool()
    }

    func createAnotherTool() async {
        await creatorDiscard()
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
            resetCreatorTrialState()
            creatorGenerateMachine.reset()
            stopCreatorGenerateWatch()
            panelDismissal.clear(.createErrorBanner)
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
            toast(draft.install?.message ?? "创建成功")
            notify()
            await maybeAutoTrialAfterCreate()
        } catch {
            creatorBusy = false
            toast(error.localizedDescription)
            notify()
        }
    }

    func maybeAutoTrialAfterCreate() async {
        guard let draft = creatorDraft, draft.phase == .installed || (draft.install?.ok ?? false) else {
            return
        }
        let snapshot = draft.preview.map(CreatorCreateFlowLogic.ToolSnapshot.init(preview:))
        let decision = CreatorCreateFlowLogic.trialDecision(
            enabled: creatorTrialEnabled,
            installed: true,
            tool: snapshot
        )
        creatorTrialSkipHint = CreatorCreateFlowLogic.skipHint(for: decision)
        creatorTrialNeedsConfirm = decision == .skipDangerous
        notify()
        guard decision == .run else { return }
        await runCreatorPreviewTrial()
    }

    func confirmAndTrialCreator(confirmHandler: @escaping (DangerCopy.Request) -> Bool) async {
        guard creatorTrialNeedsConfirm, let preview = creatorDraft?.preview else { return }
        let request = DangerCopy.request(
            toolId: preview.id,
            actionId: preview.actions.first?.id ?? "run",
            permissions: preview.permissions,
            actionLabel: preview.name
        )
        guard confirmHandler(request) else { return }
        creatorTrialNeedsConfirm = false
        creatorTrialSkipHint = nil
        await runCreatorPreviewTrial()
    }

    /// Preview trial via `creator_test` (draft dir). Does not call `run`, so it
    /// does not write history, usage stats, or the action result cache.
    private func runCreatorPreviewTrial() async {
        creatorBusy = true
        notify()
        let started = Date()
        do {
            let draft = try await withThrowingTimeout(CreatorCreateFlowLogic.trialTimeoutSeconds) {
                try await self.client.creatorTest()
            }
            applyDraft(draft)
            if let test = draft.test {
                creatorTrialOutcome = CreatorCreateFlowLogic.outcome(from: test)
            } else {
                creatorTrialOutcome = .init(kind: .failure, error: "试跑没有返回结果")
            }
            creatorTrialSkipHint = nil
            creatorBusy = false
            notify()
        } catch IPCError.timeout {
            let ms = UInt64(Date().timeIntervalSince(started) * 1000)
            creatorTrialOutcome = .init(
                kind: .timeout,
                durationMs: ms,
                error: "预览试跑超过 \(Int(CreatorCreateFlowLogic.trialTimeoutSeconds))s"
            )
            creatorBusy = false
            notify()
        } catch {
            creatorTrialOutcome = .init(kind: .failure, error: error.localizedDescription)
            creatorBusy = false
            notify()
        }
    }

    private func resetCreatorTrialState() {
        creatorTrialOutcome = nil
        creatorTrialSkipHint = nil
        creatorTrialNeedsConfirm = false
        creatorTrialFullOutputVisible = false
    }

    private func startCreatorGenerateWatch() {
        stopCreatorGenerateWatch()
        creatorGenerateWatchTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                guard let self else { return }
                if self.creatorGenerateMachine.phase == .generating {
                    self.notify()
                } else {
                    return
                }
            }
        }
    }

    private func stopCreatorGenerateWatch() {
        creatorGenerateWatchTask?.cancel()
        creatorGenerateWatchTask = nil
    }

    private func withThrowingTimeout<T>(
        _ seconds: TimeInterval,
        operation: @escaping () async throws -> T
    ) async throws -> T {
        try await withThrowingTaskGroup(of: T.self) { group in
            group.addTask { try await operation() }
            group.addTask {
                try await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000))
                throw IPCError.timeout
            }
            guard let result = try await group.next() else {
                throw IPCError.timeout
            }
            group.cancelAll()
            return result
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
            selectedIndex = -1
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
                historySelectedIndex, count: max(historyDisplayRows().count, 1)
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

    func historyFetchedRows() -> [HistoryListItem] {
        let trimmed = historyQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            return auditTail.map { .audit($0, title: historyTitle(for: $0)) }
        }
        return historyHits.map { .hit($0) }
    }

    func historyFilterEntries() -> [HistoryFilterLogic.Entry] {
        historyFetchedRows().map(historyFilterEntry(for:))
    }

    func historyToolChips() -> [HistoryFilterLogic.ToolChip] {
        HistoryFilterLogic.topToolChips(
            from: historyFilterEntries(),
            selectedToolId: historyFilters.toolId
        )
    }

    func historyDisplayRows() -> [HistoryListItem] {
        let fetched = historyFetchedRows()
        let indices = HistoryFilterLogic.applyIndices(
            count: fetched.count,
            filters: historyFilters,
            entryAt: { [self] i in historyFilterEntry(for: fetched[i]) }
        )
        return indices.map { fetched[$0] }
    }

    func setHistoryStatusFilter(_ status: HistoryFilterLogic.Status) {
        guard historyFilters.status != status else { return }
        historyFilters.status = status
        historySelectedIndex = 0
        notify()
    }

    func setHistoryTimeFilter(_ range: HistoryFilterLogic.TimeRange) {
        guard historyFilters.time != range else { return }
        historyFilters.time = range
        historySelectedIndex = 0
        notify()
    }

    func setHistoryToolFilter(_ toolId: String?) {
        let next = (toolId?.isEmpty == false) ? toolId : nil
        guard historyFilters.toolId != next else { return }
        historyFilters.toolId = next
        historySelectedIndex = 0
        notify()
    }

    private func historyFilterEntry(for item: HistoryListItem) -> HistoryFilterLogic.Entry {
        switch item {
        case .audit(let record, let title):
            let registry = tools.first(where: { $0.id == record.toolId })?.name
            return HistoryFilterLogic.entry(from: record, title: title, registryName: registry)
        case .hit(let hit):
            let registry = tools.first(where: { $0.id == hit.toolId })?.name
            return HistoryFilterLogic.entry(from: hit, registryName: registry)
        }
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

    func setHistorySegment(_ segment: HistoryPaneSegment) {
        guard historySegment != segment else { return }
        historySegment = segment
        if segment == .chats {
            chatHistorySelectedIndex = 0
            notify()
            Task { await reloadChatHistoryPane() }
        } else {
            historySelectedIndex = 0
            notify()
        }
    }

    func setChatHistoryQuery(_ q: String) {
        chatHistoryQuery = q
        chatHistorySearchTask?.cancel()
        chatHistoryDebounce.cancel()
        let trimmed = q.trimmingCharacters(in: .whitespacesAndNewlines)
        if trimmed.isEmpty {
            chatSearchHits = []
            chatHistoryError = nil
            chatHistorySelectedIndex = 0
            notify()
            Task { await refreshChatRecentSessions() }
            return
        }
        _ = chatHistoryDebounce.schedule(delay: ChatHistoryLogic.debounceSeconds) { [weak self] gen in
            Task { @MainActor in
                guard let self, self.chatHistoryDebounce.isCurrent(gen) else { return }
                await self.runChatHistorySearch(trimmed, generation: gen)
            }
        }
    }

    func reloadChatHistoryPane() async {
        if ChatHistoryLogic.isBlankQuery(chatHistoryQuery) {
            await refreshChatRecentSessions()
        } else {
            await runChatHistorySearch(
                chatHistoryQuery.trimmingCharacters(in: .whitespacesAndNewlines),
                generation: chatHistoryDebounce.generation
            )
        }
    }

    func refreshChatRecentSessions() async {
        chatHistoryLoading = true
        notify()
        do {
            let sessions = try await client.listChats()
            chatRecentSessions = Array(sessions.prefix(ChatHistoryLogic.listLimit))
            chatHistoryError = nil
            chatHistorySelectedIndex = SpotlightKeyboard.clampSelection(
                chatHistorySelectedIndex, count: max(chatHistoryRows().count, 1)
            )
        } catch {
            chatHistoryError = error.localizedDescription
        }
        chatHistoryLoading = false
        notify()
    }

    private func runChatHistorySearch(_ q: String, generation: UInt64) async {
        chatHistoryLoading = true
        notify()
        do {
            async let hitsTask = client.searchChats(query: q, limit: ChatHistoryLogic.listLimit)
            async let sessionsTask = client.listChats()
            let hits = try await hitsTask
            let sessions = try await sessionsTask
            guard chatHistoryDebounce.isCurrent(generation) else { return }
            chatSearchHits = hits
            chatRecentSessions = Array(sessions.prefix(ChatHistoryLogic.listLimit))
            chatHistoryError = nil
            chatHistorySelectedIndex = 0
        } catch is CancellationError {
            return
        } catch {
            guard chatHistoryDebounce.isCurrent(generation) else { return }
            chatHistoryError = error.localizedDescription
        }
        guard chatHistoryDebounce.isCurrent(generation) else { return }
        chatHistoryLoading = false
        notify()
    }

    /// Open an existing chat session from history. Does not create a new chat.
    func openSelectedChatHistory() async {
        let rows = chatHistoryRows()
        guard let target = ChatHistoryLogic.openTarget(
            rows: rows,
            selectedIndex: chatHistorySelectedIndex
        ) else { return }
        await openChatHistorySession(target)
    }

    func openChatHistorySession(_ target: ChatHistoryOpenTarget) async {
        do {
            let session = try await client.showChat(id: target.sessionId)
            applyChatSession(session)
            if let model = target.model, !model.isEmpty, !ChatClient.isPlaceholderModel(model) {
                chatModel = model
                chatLocality = ChatClient.resolve(model: model).0.locality
            }
            if let effort = target.effort?.trimmingCharacters(in: .whitespacesAndNewlines), !effort.isEmpty {
                chatEffort = effort
            }
            tab = .chat
            notify()
            Task { await refreshChatRuntimeStatus() }
        } catch {
            toast(error.localizedDescription)
        }
    }

    func rerunSelectedHistory(confirmHandler: @escaping (DangerCopy.Request) -> Bool) async {
        if historySegment == .chats {
            await openSelectedChatHistory()
            return
        }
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
            guard confirmHandler(dangerRequest(toolId: toolId, actionId: actionId, label: label)) else { return }
            confirmed = true
        } else {
            guard confirmHandler(dangerRequest(toolId: toolId, actionId: actionId, label: label)) else { return }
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

    // MARK: - Chat

    func ensureChatSession(preserveMessages: Bool = false) async {
        if chatModels.isEmpty || chatModel.isEmpty || ChatClient.isPlaceholderModel(chatModel) {
            await refreshChatModels()
        }
        if chatSessionId != nil {
            return
        }
        guard !chatModel.isEmpty, !ChatClient.isPlaceholderModel(chatModel) else {
            let provider = ChatClient.resolve(model: chatModel).0
            presentChatError(
                ChatErrorMapper.map(
                    message: "未发现本地聊天模型",
                    provider: provider,
                    model: chatModel
                )
            )
            return
        }
        do {
            await refreshChatSessionDefaults()
            // New sessions take model/effort from chat-module settings, not the open session.
            let session: ChatSessionView = try await client.call(
                "chat_new",
                params: [:],
                as: ChatSessionView.self
            )
            applyChatSession(session, replaceMessages: !preserveMessages)
        } catch {
            let provider = ChatClient.resolve(model: chatModel).0
            presentChatError(ChatErrorMapper.map(error: error, provider: provider, model: chatModel))
        }
    }

    func newChat() async {
        do {
            await refreshChatSessionDefaults()
            let session: ChatSessionView = try await client.call(
                "chat_new",
                params: [:],
                as: ChatSessionView.self
            )
            applyChatSession(session)
            clearChatError()
        } catch {
            toast(error.localizedDescription)
        }
    }

    /// Persist reasoning effort on the current chat session.
    func setChatEffort(_ effort: String) async {
        let trimmed = effort.trimmingCharacters(in: .whitespacesAndNewlines)
        let next = trimmed.isEmpty ? "default" : trimmed
        chatEffort = next
        notify()
        if chatSessionId == nil {
            await ensureChatSession()
        }
        chatEffort = next
        guard let id = chatSessionId else { return }
        do {
            let session: ChatSessionView = try await client.call(
                "chat_set_effort",
                params: ["id": id, "effort": next],
                as: ChatSessionView.self
            )
            if let stored = session.effort, !stored.isEmpty {
                chatEffort = stored
            } else {
                chatEffort = next
            }
            rememberChatSessionActivity(session)
            notify()
        } catch {
            toast("保存推理强度失败：\(error.localizedDescription)")
        }
    }

    func setChatModel(_ model: String) {
        chatModel = model
        let resolved = ChatClient.resolve(model: model)
        chatLocality = resolved.0.locality
        clearChatError()
        Task {
            if chatSessionId == nil {
                await ensureChatSession()
            }
            chatModel = model
            chatLocality = ChatClient.resolve(model: model).0.locality
            notify()
            guard let id = chatSessionId else { return }
            if let session: ChatSessionView = try? await client.call(
                "chat_set_model",
                params: ["id": id, "model": model],
                as: ChatSessionView.self
            ) {
                rememberChatSessionActivity(session)
            }
        }
        notify()
    }

    /// Fill the search field with a draft query without submitting.
    func applyDraftQuery(_ q: String) {
        query = q
        notify()
    }

    /// Clear the Spotlight query without changing tab (after sending chat).
    func clearSpotlightQuery() {
        query = ""
        mergedHits = []
        ghost = nil
        selectedIndex = -1
        if tab == .tools {
            mode = .collapsed
        }
        notify()
    }

    func ensureChatContext(force: Bool = false) async {
        if chatContextLoaded, !force { return }
        do {
            let ctx = try await client.chatContext()
            let prompt = ctx.systemPrompt.trimmingCharacters(in: .whitespacesAndNewlines)
            chatContextPrompt = prompt.isEmpty ? ChatContextView.fallbackSystemPrompt : prompt
            // chat_context.effort is the settings default, not the open session.
            if !ctx.effort.isEmpty {
                chatDefaultEffort = ctx.effort
            }
            chatContextLoaded = true
        } catch {
            if !chatContextLoaded {
                chatContextPrompt = ChatContextView.fallbackSystemPrompt
            }
        }
    }

    /// Reload chat-module defaults used when creating sessions or opening legacy files.
    func refreshChatSessionDefaults() async {
        // chat_context is prefs-only and avoids the slower get_agents catalog path.
        if let ctx = try? await client.chatContext(), !ctx.effort.isEmpty {
            chatDefaultEffort = ctx.effort
        }
    }

    /// Open automation tab and draft from an explicit prompt (chat suggestion / tools row).
    func openAutomationDraft(from prompt: String) async {
        let trimmed = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        selectTab(.automation)
        automationSubmitGeneration += 1
        let gen = automationSubmitGeneration
        beginAutomationDraftThinking()
        await draftAutomation(from: trimmed, generation: gen)
    }

    /// Run a capability suggested by chat (`run_tool` card).
    func runSuggestedTool(
        toolId: String,
        actionId: String,
        label: String,
        confirmHandler: @escaping (DangerCopy.Request) -> Bool
    ) async {
        let match = ActionMatch(
            toolId: toolId,
            toolName: toolId,
            actionId: actionId,
            label: label,
            key: actionId,
            kind: .action,
            score: 1,
            source: .aiSuggest,
            requiresConfirm: true
        )
        var confirmed: Bool? = nil
        if match.requiresConfirm {
            let ok = confirmHandler(dangerRequest(for: match))
            guard ok else { return }
            confirmed = true
        }

        let sessionId = chatSessionId
        let callPayload = ChatEventLog.toolCallPayload(
            toolId: toolId,
            actionId: actionId,
            label: label
        )
        if let sessionId {
            await logChatEventQuietly(
                sessionId: sessionId,
                kind: "tool_call",
                payload: callPayload
            )
        }
        appendLocalChatEvent(kind: "tool_call", content: nil, payload: callPayload)
        notify()

        onActionWillRun?()
        isRunning = true
        notify()
        let started = Date()
        defer {
            isRunning = false
            notify()
        }

        func durationMs() -> Int {
            max(0, Int(Date().timeIntervalSince(started) * 1000))
        }

        func finishResult(ok: Bool, summary: String?, error: String?) async {
            let payload = ChatEventLog.toolResultPayload(
                toolId: toolId,
                actionId: actionId,
                ok: ok,
                summary: summary,
                error: error,
                durationMs: durationMs()
            )
            if let sessionId {
                await logChatEventQuietly(
                    sessionId: sessionId,
                    kind: "tool_result",
                    content: ok ? summary : error,
                    payload: payload
                )
            }
            appendLocalChatEvent(
                kind: "tool_result",
                content: ok ? summary : error,
                payload: payload
            )
            if let sessionId {
                await refreshChatShowQuietly(sessionId: sessionId)
            }
        }

        do {
            let result = try await client.run(
                tool: match.toolId,
                action: match.actionId,
                model: match.modelId,
                confirmed: confirmed,
                source: "panel"
            )
            lastMessage = result.message
            if !result.ok {
                toast(result.message)
            }
            await finishResult(
                ok: result.ok,
                summary: result.ok ? result.message : nil,
                error: result.ok ? nil : result.message
            )
            notify()
        } catch let IPCError.remote(msg, _) where msg.lowercased().contains("confirm") {
            let ok = confirmHandler(dangerRequest(for: match))
            guard ok else {
                await finishResult(ok: false, summary: nil, error: "已取消")
                return
            }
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
                await finishResult(
                    ok: result.ok,
                    summary: result.ok ? result.message : nil,
                    error: result.ok ? nil : result.message
                )
                notify()
            } catch {
                toast(error.localizedDescription)
                await finishResult(ok: false, summary: nil, error: error.localizedDescription)
                if let sessionId {
                    await logRecoverableChatErrorQuietly(
                        sessionId: sessionId,
                        message: error.localizedDescription
                    )
                }
            }
        } catch {
            toast(error.localizedDescription)
            await finishResult(ok: false, summary: nil, error: error.localizedDescription)
            if let sessionId {
                await logRecoverableChatErrorQuietly(
                    sessionId: sessionId,
                    message: error.localizedDescription
                )
            }
        }
    }

    /// Persist a chat event; failures stay silent so the user is never interrupted.
    private func logChatEventQuietly(
        sessionId: String,
        kind: String,
        content: String? = nil,
        payload: [String: Any]
    ) async {
        let params = ChatEventLog.logEventParams(
            sessionId: sessionId,
            kind: kind,
            content: content,
            payload: payload
        )
        _ = try? await client.call(
            "chat_log_event",
            params: params,
            as: ChatLogEventResult.self
        )
    }

    private func logRecoverableChatErrorQuietly(sessionId: String, message: String) async {
        let presentation = ChatErrorMapper.map(
            message: message,
            provider: ChatClient.recoveryProvider(for: chatModel),
            model: chatModel
        )
        switch presentation.kind {
        case .unknown:
            return
        default:
            await logChatEventQuietly(
                sessionId: sessionId,
                kind: "error",
                content: presentation.displayText,
                payload: ["code": String(describing: presentation.kind)]
            )
        }
    }

    private func appendLocalChatEvent(kind: String, content: String?, payload: [String: Any]) {
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        if chatItems.isEmpty, !chatMessages.isEmpty {
            chatItems = ChatEventLog.items(fromMessages: chatMessages)
        }
        chatItems.append(
            ChatEventLog.localEventItem(
                after: chatItems,
                kind: kind,
                content: content,
                payload: payload,
                createdAt: now
            )
        )
    }

    private func refreshChatShowQuietly(sessionId: String) async {
        guard let session: ChatSessionView = try? await client.call(
            "chat_show",
            params: ["id": sessionId],
            as: ChatSessionView.self
        ) else { return }
        applyChatSession(session, replaceMessages: true, reconcileLocalEvents: true)
    }

    /// Tools tab with a matched/selected row keeps Enter → run tool; otherwise chat.
    func submitRoutesToChat() -> Bool {
        let toolsMode: String
        switch mode {
        case .collapsed: toolsMode = "collapsed"
        case .searchResults: toolsMode = "results"
        case .allTools: toolsMode = "full"
        }
        let count: Int
        switch (tab, mode) {
        case (.tools, .searchResults):
            count = mergedHits.count
        case (.tools, .allTools):
            count = navigableToolDisplayRows().count
        default:
            count = 0
        }
        return SpotlightHeight.submitRoutesToChat(
            tabIsTools: tab == .tools,
            toolsMode: toolsMode,
            searchHitCount: count,
            selectedIndex: selectedIndex
        )
    }

    func sendChat(_ text: String) async {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        guard !chatStreaming else { return }
        clearChatError()

        // Optimistic first paint: user bubble + thinking placeholder before any daemon/model I/O.
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        ChatOptimisticSend.applyOptimisticMessages(to: &chatMessages, text: trimmed, now: now)
        if chatItems.isEmpty, chatMessages.count > 2 {
            chatItems = ChatEventLog.items(fromMessages: Array(chatMessages.dropLast(2)))
        }
        ChatEventLog.appendOptimisticMessages(to: &chatItems, text: trimmed, now: now)
        chatStreaming = true
        chatStatus = "生成中…"
        notify()

        if ChatSessionIdlePolicy.shouldStartNewSession(
            lastActivityAt: chatSessionLastActivityAt,
            now: now,
            hasExistingSession: chatSessionId != nil
        ) {
            if chatMessages.count >= 2 {
                chatMessages = Array(chatMessages.suffix(2))
            }
            ChatEventLog.keepSuffixForIdleSplit(items: &chatItems)
            chatSessionId = nil
            notify()
        }

        if chatSessionId == nil {
            await ensureChatSession(preserveMessages: true)
        }
        guard let sessionId = chatSessionId else {
            ChatOptimisticSend.retainUserDropEmptyAssistant(messages: &chatMessages)
            ChatEventLog.retainUserDropEmptyAssistant(items: &chatItems)
            chatStreaming = false
            if chatError == nil {
                let provider = ChatClient.resolve(model: chatModel).0
                presentChatError(
                    ChatErrorMapper.map(
                        message: chatModel.isEmpty ? "未发现本地聊天模型" : "无法创建聊天会话",
                        provider: provider,
                        model: chatModel
                    )
                )
            }
            notify()
            return
        }

        // Persist after first paint; await keeps JSONL ordered without blocking the optimistic UI frame.
        _ = try? await client.call(
            "chat_append",
            params: ["id": sessionId, "role": "user", "content": trimmed],
            as: ChatMessageView.self
        )
        chatSessionLastActivityAt = now

        await finishAssistantStream(sessionId: sessionId)
    }

    /// Replace an assistant reply using the conversation before it. Session / model / effort stay put.
    func regenerateAssistant(at index: Int) async {
        guard !chatStreaming else { return }
        let now = UInt64(Date().timeIntervalSince1970 * 1000)
        guard let plan = ChatRegenerateLogic.plan(
            messages: chatMessages,
            assistantIndex: index,
            streaming: chatStreaming,
            model: chatModel,
            effort: chatEffort,
            sessionId: chatSessionId,
            now: now
        ) else { return }
        let oldMessage = chatMessages[index]
        clearChatError()
        ChatRegenerateLogic.apply(plan, to: &chatMessages)
        if chatItems.isEmpty {
            chatItems = ChatEventLog.items(fromMessages: chatMessages)
        } else {
            ChatRegenerateLogic.applyToItems(plan, items: &chatItems, now: now)
        }
        chatStreaming = true
        chatStatus = "生成中…"
        notify()

        guard let sessionId = plan.preservedSessionId ?? chatSessionId else {
            ChatOptimisticSend.retainUserDropEmptyAssistant(messages: &chatMessages)
            ChatEventLog.retainUserDropEmptyAssistant(items: &chatItems)
            chatStreaming = false
            notify()
            return
        }
        let succeeded = await finishAssistantStream(sessionId: sessionId)
        if succeeded {
            let newContent = chatMessages.last(where: { $0.role == "assistant" })?.content ?? ""
            await persistRegenerateSupersede(
                sessionId: sessionId,
                oldMessage: oldMessage,
                newContent: newContent
            )
        }
    }

    /// After a successful regenerate, hide the old assistant row so reload does not show two replies.
    /// Missing ordinals (legacy sessions) skip the call. Failures stay silent.
    private func persistRegenerateSupersede(
        sessionId: String,
        oldMessage: ChatMessageView,
        newContent: String
    ) async {
        let shown: ChatSessionView?
        do {
            shown = try await client.showChat(id: sessionId)
        } catch {
            shown = nil
        }
        let resolved: ChatSupersedeLogic.ResolveResult
        if let shown {
            resolved = ChatSupersedeLogic.resolve(
                sessionId: sessionId,
                itemsFieldPresent: shown.itemsFieldPresent,
                items: shown.items,
                oldMessage: oldMessage,
                newContent: newContent
            )
        } else {
            resolved = .skip(.missingItems)
        }
        _ = await ChatSupersedeLogic.persist(resolved: resolved) { [client] request in
            try await client.supersedeChatMessage(
                id: request.sessionId,
                ordinal: request.ordinal,
                supersededBy: request.supersededBy
            )
        }
    }

    func stopChat() {
        chatClient.cancel()
        chatStreaming = false
        chatStatus = "已停止"
        notify()
    }

    /// Stream into the trailing assistant placeholder. Does not append a user turn.
    @discardableResult
    private func finishAssistantStream(sessionId: String) async -> Bool {
        let route = ChatClient.resolveRoute(model: chatModel)
        let history = chatMessages.dropLast().map { (role: $0.role, content: $0.content) }
        await ensureChatContext()
        let systemPrompt = chatContextPrompt
        let effortForSend = chatEffort
        var succeeded = false
        do {
            let full = try await chatClient.streamRoute(
                route,
                messages: Array(history),
                appendSystemPrompt: systemPrompt,
                effort: effortForSend
            ) { [weak self] piece in
                Task { @MainActor in
                    guard let self, !self.chatMessages.isEmpty else { return }
                    let last = self.chatMessages.count - 1
                    let prev = self.chatMessages[last]
                    let next = prev.content + piece
                    self.chatMessages[last] = ChatMessageView(
                        role: "assistant",
                        content: next,
                        createdAt: prev.createdAt,
                        id: prev.messageId
                    )
                    ChatEventLog.updateLastAssistantContent(in: &self.chatItems, content: next)
                    self.notify()
                }
            }
            _ = try? await client.call(
                "chat_append",
                params: ["id": sessionId, "role": "assistant", "content": full],
                as: ChatMessageView.self
            )
            clearChatError()
            chatStatus = "\(route.locality) · \(chatModel)"
            chatSessionLastActivityAt = UInt64(Date().timeIntervalSince1970 * 1000)
            succeeded = true
        } catch is CancellationError {
            chatStatus = "已停止"
        } catch {
            if chatMessages.last?.content.isEmpty == true {
                chatMessages.removeLast()
                ChatEventLog.retainUserDropEmptyAssistant(items: &chatItems)
            }
            // Keep the failure visible in the transcript (not only toast/status).
            let presentation = ChatErrorMapper.map(
                error: error,
                provider: ChatClient.recoveryProvider(for: chatModel),
                model: route.storageLabel
            )
            let errorAt = UInt64(Date().timeIntervalSince1970 * 1000)
            let errorText = "⚠️ \(presentation.displayText)"
            chatMessages.append(
                ChatMessageView(
                    role: "assistant",
                    content: errorText,
                    createdAt: errorAt
                )
            )
            if chatItems.isEmpty {
                chatItems = ChatEventLog.items(fromMessages: chatMessages)
            } else {
                chatItems.append(
                    ChatEventItemView(
                        ordinal: (chatItems.last?.ordinal ?? -1) + 1,
                        kind: "message",
                        role: "assistant",
                        content: errorText,
                        createdAt: errorAt
                    )
                )
            }
            presentChatError(presentation)
        }
        chatStreaming = false
        notify()
        return succeeded
    }

    func retryLastChat() async {
        guard let lastUser = chatMessages.last(where: { $0.role == "user" }) else { return }
        while chatMessages.last?.role == "assistant" {
            chatMessages.removeLast()
        }
        if chatMessages.last?.role == "user" {
            chatMessages.removeLast()
        }
        ChatEventLog.dropLastAssistantMessages(items: &chatItems)
        await sendChat(lastUser.content)
    }

    private func applyChatSession(
        _ session: ChatSessionView,
        replaceMessages: Bool = true,
        reconcileLocalEvents: Bool = false
    ) {
        chatSessionId = session.id
        chatTitle = session.title
        if let model = session.model, !ChatClient.isPlaceholderModel(model) {
            chatModel = model
        }
        if let effort = session.effort?.trimmingCharacters(in: .whitespacesAndNewlines), !effort.isEmpty {
            chatEffort = effort
        } else {
            chatEffort = chatDefaultEffort.isEmpty ? "default" : chatDefaultEffort
        }
        rememberChatSessionActivity(session)
        if replaceMessages {
            if reconcileLocalEvents {
                chatItems = ChatEventLog.reconcile(session: session, localItems: chatItems)
            } else {
                chatItems = ChatEventLog.resolvedItems(from: session)
            }
            if session.itemsFieldPresent, !(session.items.isEmpty && !session.messages.isEmpty) {
                chatMessages = ChatEventLog.messages(from: chatItems)
            } else {
                chatMessages = session.messages
            }
            chatStatus = session.title
        } else if !chatStreaming {
            chatStatus = session.title
        }
        let route = ChatClient.resolveRoute(model: chatModel)
        chatLocality = route.locality
        notify()
    }

    private func rememberChatSessionActivity(_ session: ChatSessionView) {
        chatSessionLastActivityAt = ChatSessionIdlePolicy.lastActivityAt(
            createdAt: session.createdAt,
            updatedAt: session.updatedAt,
            lastMessageAt: (session.itemsFieldPresent
                ? ChatEventLog.messages(from: session.items).last?.createdAt
                : session.messages.last?.createdAt)
        )
    }

    // MARK: - Automation

    func refreshAutomations() async {
        do {
            automations = try await client.call(
                "automation_list",
                params: [:],
                as: [AutomationView].self
            )
            automationStatus = "\(automations.count) 条自动化"
            await refreshAutomationLatestRuns()
        } catch {
            automationStatus = error.localizedDescription
        }
        notify()
    }

    func refreshAutomationLatestRuns() async {
        do {
            let runs: [AutomationRunView] = try await client.call(
                "automation_runs",
                params: ["limit": 100],
                as: [AutomationRunView].self
            )
            automationLatestRuns = AutomationLatestRuns.indexLatest(from: runs)
        } catch {
            // best-effort
        }
        notify()
    }

    func loadAutomationRuns(id: String) async {
        // Explicit reopen clears sticky dismissal for this surface.
        panelDismissal.clear(.automationRunsDetail)
        await loadAutomationRunsQuietly(id: id, toastOnError: true)
        automationRunsFocusRunId = nil
        notify()
    }

    /// Refresh an already-open runs pane without reopening sticky dismissal.
    private func loadAutomationRunsQuietly(id: String, toastOnError: Bool = false) async {
        do {
            let runs: [AutomationRunView] = try await client.call(
                "automation_runs",
                params: ["id": id, "limit": 30],
                as: [AutomationRunView].self
            )
            automationRunsDetail = runs
            automationRunsDetailId = id
        } catch {
            if toastOnError {
                toast(error.localizedDescription)
                automationRunsDetail = []
                automationRunsDetailId = id
            }
        }
        notify()
    }

    /// Open run details and highlight `runId` (notification click).
    func focusAutomationRun(automationId: String, runId: String) async {
        if tab != .automation {
            selectTab(.automation)
        }
        await refreshAutomations()
        await loadAutomationRuns(id: automationId)
        automationRunsFocusRunId = runId
        if let idx = automations.firstIndex(where: { $0.id == automationId }) {
            automationSelectedIndex = idx
        }
        notify()
    }

    func dismissAutomationRunsDetail() {
        if let id = automationRunsDetailId {
            panelDismissal.dismiss(
                .automationRunsDetail,
                eventId: PanelDismissalState.automationRunsEventId(id)
            )
        }
        automationRunsDetailId = nil
        automationRunsDetail = []
        automationRunsFocusRunId = nil
        automationConfirmingCapabilityId = nil
        automationConfirmError = nil
        automationConfirmShowRerun = false
        notify()
    }

    /// Refresh only this automation's runs and list-row summary. Does not
    /// reload the whole automation list or other tabs.
    func refreshAutomationRunSlice(id: String) async {
        do {
            let runs: [AutomationRunView] = try await client.call(
                "automation_runs",
                params: ["id": id, "limit": 30],
                as: [AutomationRunView].self
            )
            let slice = AutomationPendingConfirmLogic.applyTargetedRunRefresh(
                automationId: id,
                fetchedRuns: runs,
                latestRuns: automationLatestRuns,
                detailAutomationId: automationRunsDetailId,
                detailRuns: automationRunsDetail
            )
            automationLatestRuns = slice.latestRuns
            automationRunsDetail = slice.detailRuns
        } catch {
            // Keep the previous row / panel if the targeted refresh fails.
        }
        if let fresh: AutomationView = try? await client.call(
            "automation_show",
            params: ["id": id],
            as: AutomationView.self
        ), let idx = automations.firstIndex(where: { $0.id == id }) {
            automations[idx] = fresh
        }
        notify()
    }

    func cancelPhase(for runId: String) -> AutomationCancelRunLogic.Phase {
        automationCancelMachines[runId]?.phase ?? .idle
    }

    func cancelAutomationRun(runId: String) async {
        let status = currentAutomationRunStatus(runId: runId)
        var machine = automationCancelMachines[runId] ?? AutomationCancelRunMachine()
        guard let token = machine.tap(status: status) else { return }
        automationCancelMachines[runId] = machine
        notify()

        let timeoutTask = Task { @MainActor in
            try? await Task.sleep(
                nanoseconds: UInt64(AutomationCancelRunLogic.responseTimeout * 1_000_000_000)
            )
            guard !Task.isCancelled else { return }
            var current = self.automationCancelMachines[runId] ?? AutomationCancelRunMachine()
            if current.timeoutIfStopping(generation: token) {
                self.automationCancelMachines[runId] = current
                self.toast(AutomationCancelRunLogic.timeoutMessage)
            }
        }

        do {
            try await client.automationCancelRun(runId: runId)
            timeoutTask.cancel()
            var current = automationCancelMachines[runId] ?? machine
            current.succeed(generation: token)
            automationCancelMachines[runId] = current
            applyCancelledLocally(runId: runId)
            notify()
            if let id = automationId(forRunId: runId) {
                await refreshAutomationRunSlice(id: id)
            } else {
                await refreshAutomationLatestRuns()
            }
        } catch {
            timeoutTask.cancel()
            var current = automationCancelMachines[runId] ?? machine
            let message = AutomationCancelRunLogic.userFacingError(error)
            // A late failure after the 2s restore still surfaces the backend copy.
            if current.phase == .stopping {
                current.fail(generation: token, message: message)
                automationCancelMachines[runId] = current
            }
            toast(message)
            notify()
        }
    }

    private func currentAutomationRunStatus(runId: String) -> String {
        if let run = automationRunsDetail.first(where: { $0.runId == runId }) {
            return run.status
        }
        if let latest = automationLatestRuns.values.first(where: { $0.runId == runId }) {
            return latest.status
        }
        return "running"
    }

    private func automationId(forRunId runId: String) -> String? {
        if let run = automationRunsDetail.first(where: { $0.runId == runId }) {
            return run.automationId
        }
        return automationLatestRuns.first(where: { $0.value.runId == runId })?.key
    }

    private func applyCancelledLocally(runId: String) {
        automationRunsDetail = automationRunsDetail.map { run in
            run.runId == runId ? AutomationCancelRunLogic.cancelledRun(run) : run
        }
        for (id, latest) in automationLatestRuns where latest.runId == runId {
            automationLatestRuns[id] = AutomationLatestRunSummary(
                automationId: latest.automationId,
                runId: latest.runId,
                status: "cancelled",
                triggeredAt: latest.triggeredAt,
                error: AutomationCancelRunLogic.cancelledError,
                outputSummary: latest.outputSummary,
                startedAt: latest.startedAt,
                capabilityCalls: latest.capabilityCalls
            )
        }
    }

    func beginEditAutomation(id: String) {
        guard let item = automations.first(where: { $0.id == id }) else { return }
        let edit = AutomationDraftEdit.from(automation: item)
        var payload = edit.toCreatePayload(existingId: id)
        payload["source"] = "edit"
        automationEditingId = id
        automationDraftPayload = payload
        let summary = AutomationDraftSummary.from(payload: payload)
        automationDraftSummary = summary
        automationDraftEventId = PanelDismissalState.automationDraftEventId(
            editingId: id,
            name: summary.name,
            prompt: summary.prompt
        )
        panelDismissal.clear(.automationDraft)
        clearAutomationChatHint(recordDismissal: false)
        automationStatus = "编辑：\(item.name)"
        notify()
    }

    func setAutomationSelectedIndex(_ index: Int) {
        automationSelectedIndex = SpotlightKeyboard.clampSelection(index, count: max(automations.count, 1))
        notify()
    }

    func discardAutomationDraft() {
        if let draft = automationDraftSummary {
            let eventId = automationDraftEventId
                ?? PanelDismissalState.automationDraftEventId(
                    editingId: automationEditingId,
                    name: draft.name,
                    prompt: draft.prompt
                )
            panelDismissal.dismiss(.automationDraft, eventId: eventId)
        }
        automationDraftPayload = nil
        automationDraftJSON = nil
        automationDraftSummary = nil
        automationDraftEventId = nil
        automationEditingId = nil
        automationStatus = "\(automations.count) 条自动化"
        notify()
    }

    func clearAutomationChatHint(recordDismissal: Bool = true) {
        guard automationChatHint != nil else { return }
        if recordDismissal, let eventId = automationChatHintEventId {
            panelDismissal.dismiss(.automationChatHint, eventId: eventId)
        }
        automationChatHint = nil
        automationChatHintEventId = nil
        notify()
    }

    func dismissAutomationChatHint() {
        clearAutomationChatHint(recordDismissal: true)
    }

    func showAutomationNotRecognizedHint() {
        let message = AutomationDraftSummary.notAutomationHintMessage
        automationChatHint = message
        automationChatHintEventId = PanelDismissalState.automationHintEventId(
            generation: automationSubmitGeneration,
            message: message
        )
        automationStatus = message
        notify()
    }

    func goToChatFromAutomationHint() {
        clearAutomationChatHint(recordDismissal: true)
        selectTab(.chat)
    }

    func beginAutomationDraftThinking() {
        clearAutomationChatHint(recordDismissal: false)
        automationDraftSummary = nil
        automationDraftPayload = nil
        automationDraftJSON = nil
        automationDraftEventId = nil
        automationBusy = true
        automationStatus = AutomationDraftSummary.draftingBusyMessage
        notify()
    }

    private func setAutomationChatHint(_ message: String) {
        automationChatHint = message
        automationChatHintEventId = PanelDismissalState.automationHintEventId(
            generation: automationSubmitGeneration,
            message: message
        )
        automationStatus = message
    }

    private func adoptAutomationDraft(payload: [String: Any], jsonText: String? = nil) {
        automationChatHint = nil
        automationChatHintEventId = nil
        automationDraftPayload = payload
        let summary = AutomationDraftSummary.from(payload: payload)
        automationDraftSummary = summary
        automationDraftEventId = PanelDismissalState.automationDraftEventId(
            editingId: automationEditingId,
            name: summary.name,
            prompt: summary.prompt
        )
        panelDismissal.clear(.automationDraft)
        if let jsonText {
            automationDraftJSON = jsonText
        } else if let data = try? JSONSerialization.data(withJSONObject: payload, options: [.prettyPrinted]),
                  let text = String(data: data, encoding: .utf8)
        {
            automationDraftJSON = text
        }
    }

    func draftAutomation(from query: String, generation: UInt64? = nil) async {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return }
        let gen = generation ?? automationSubmitGeneration
        if !automationBusy {
            beginAutomationDraftThinking()
        }
        defer {
            if generation == nil || generation == automationSubmitGeneration {
                automationBusy = false
                notify()
            }
        }
        do {
            let raw: AnyCodable = try await client.call(
                "automation_draft",
                params: ["query": trimmed, "mode": "automation_tab"],
                as: AnyCodable.self
            )
            guard gen == automationSubmitGeneration else { return }
            if let dict = raw.value as? [String: Any] {
                switch AutomationDraftSummary.draftResponseKind(from: dict) {
                case .needsClarification(let message):
                    automationDraftPayload = nil
                    automationDraftSummary = nil
                    automationDraftJSON = nil
                    automationDraftEventId = nil
                    setAutomationChatHint(message)
                case .error(let message):
                    automationDraftPayload = nil
                    automationDraftSummary = nil
                    automationDraftJSON = nil
                    automationDraftEventId = nil
                    setAutomationChatHint(message)
                    toast(message)
                case .draft:
                    adoptAutomationDraft(payload: dict)
                    let name = automationDraftSummary?.name ?? "草稿"
                    let source = dict["source"] as? String ?? ""
                    if let warning = dict["warning"] as? String, !warning.isEmpty {
                        automationStatus = "草稿：\(name)（\(warning)）"
                        toast(warning)
                    } else if source == "ai" {
                        automationStatus = "AI 草稿：\(name)"
                    } else if source == "none" {
                        automationStatus = "草稿：\(name)"
                    } else {
                        automationStatus = "规则草稿：\(name)"
                    }
                }
            }
        } catch {
            guard gen == automationSubmitGeneration else { return }
            automationDraftPayload = nil
            automationDraftSummary = nil
            automationDraftEventId = nil
            setAutomationChatHint(error.localizedDescription)
            toast(error.localizedDescription)
        }
    }

    func confirmAutomationDraft(editedName: String? = nil, editedPrompt: String? = nil) async {
        var edit: AutomationDraftEdit
        if let summary = automationDraftSummary {
            edit = AutomationDraftEdit.from(summary: summary, payload: automationDraftPayload)
        } else {
            toast("没有可确认的草稿")
            return
        }
        if let editedName { edit.name = editedName }
        if let editedPrompt { edit.prompt = editedPrompt }
        await confirmAutomationDraft(edit)
    }

    func confirmAutomationDraft(_ edit: AutomationDraftEdit) async {
        guard !automationBusy else { return }
        let errors = edit.validationErrors()
        guard errors.isEmpty else {
            toast(errors.joined(separator: "；"))
            return
        }
        let existingId = automationEditingId
            ?? (automationDraftPayload?["id"] as? String)
        let draft = edit.toCreatePayload(existingId: existingId)
        automationDraftPayload = draft
        automationBusy = true
        notify()
        defer { automationBusy = false; notify() }
        do {
            var createParams: [String: Any] = [
                "name": draft["name"] as? String ?? "自动化",
                "prompt": draft["prompt"] as? String ?? "",
                "trigger": draft["trigger"] as Any,
                "agent": draft["agent"] as Any,
                "resultsTo": draft["resultsTo"] as? String ?? "notification",
                "enabled": true,
                "overwrite": true,
            ]
            if let id = draft["id"] as? String, !id.isEmpty {
                createParams["id"] = id
                createParams["enabled"] = automations.first(where: { $0.id == id })?.enabled ?? true
            }
            let created: AutomationView = try await client.call(
                "automation_create",
                params: createParams,
                as: AutomationView.self
            )
            let wasEdit = automationEditingId != nil
            discardAutomationDraft()
            toast(wasEdit ? "已保存自动化" : "已添加到自动化列表")
            await refreshAutomations()
            if let idx = automations.firstIndex(where: { $0.id == created.id }) {
                automationSelectedIndex = idx
            } else if !automations.isEmpty {
                automationSelectedIndex = 0
            }
            // Stay on automation tab (do not jump to chat).
            if tab != .automation {
                selectTab(.automation)
            }
            notify()
        } catch {
            toast(error.localizedDescription)
        }
    }

    /// Natural-language Enter when no tool is selected.
    /// Tools → chat; Automation → always `automation_draft` (no route_intent); Chat → send.
    func handleSpotlightNaturalLanguage(_ text: String) async {
        let q = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !q.isEmpty else { return }
        guard !chatStreaming, !automationBusy else { return }
        if tab == .chat {
            await sendChat(q)
            return
        }
        if tab == .tools {
            selectTab(.chat)
            await sendChat(q)
            return
        }
        if tab == .automation {
            automationSubmitGeneration += 1
            let generation = automationSubmitGeneration
            beginAutomationDraftThinking()
            await draftAutomation(from: q, generation: generation)
            return
        }
        // Fallback (create / history): send to chat.
        selectTab(.chat)
        await sendChat(q)
    }

    /// Open the run-detail panel so the user can inspect pending confirmations.
    func openAutomationPendingConfirm(id: String) async {
        automationConfirmError = nil
        automationConfirmShowRerun = false
        await loadAutomationRuns(id: id)
        if let latest = AutomationLatestRuns.indexLatest(from: automationRunsDetail)[id] {
            automationLatestRuns[id] = latest
            notify()
        }
    }

    /// Confirm one pending capability via `automation_confirm_run`.
    func confirmAutomationPending(automationId: String, runId: String, capabilityId: String) async {
        guard automationConfirmingCapabilityId == nil else { return }
        let runs: [AutomationRunView]
        if automationRunsDetailId == automationId, !automationRunsDetail.isEmpty {
            runs = automationRunsDetail
        } else {
            runs = (try? await client.call(
                "automation_runs",
                params: ["id": automationId, "limit": 30],
                as: [AutomationRunView].self
            )) ?? []
        }
        guard let run = runs.first(where: { $0.runId == runId })
            ?? runs.max(by: { ($0.triggeredAt ?? 0) < ($1.triggeredAt ?? 0) })
        else {
            automationConfirmError = AutomationPendingConfirmLogic.missingMessage
            automationConfirmShowRerun = true
            notify()
            return
        }
        guard let pending = AutomationPendingConfirmLogic.pending(in: run, capabilityId: capabilityId)
            ?? run.pendingConfirmations.first
        else {
            automationConfirmError = AutomationPendingConfirmLogic.missingMessage
            automationConfirmShowRerun = true
            notify()
            return
        }
        guard let params = AutomationPendingConfirmLogic.confirmParams(runId: run.runId, pending: pending) else {
            automationConfirmError = AutomationPendingConfirmLogic.missingMessage
            automationConfirmShowRerun = true
            notify()
            return
        }
        automationConfirmingCapabilityId = capabilityId
        automationConfirmError = nil
        automationConfirmShowRerun = false
        notify()
        defer {
            automationConfirmingCapabilityId = nil
            notify()
        }
        do {
            let updated: AutomationRunView = try await client.call(
                "automation_confirm_run",
                params: params,
                as: AutomationRunView.self
            )
            var state = AutomationPendingConfirmPanelState(run: run)
            state.applyUpdatedRun(updated)
            if automationRunsDetailId == automationId {
                if let idx = automationRunsDetail.firstIndex(where: { $0.runId == updated.runId }) {
                    automationRunsDetail[idx] = updated
                } else {
                    automationRunsDetail.insert(updated, at: 0)
                }
            }
            automationLatestRuns[automationId] = AutomationLatestRunSummary(run: updated)
            await refreshAutomationRunSlice(id: automationId)
            let kind = AutomationRunStatusKind.from(status: updated.status)
            if kind == .needsConfirmation {
                toast("已确认，仍有待确认项")
            } else if AutomationPanelResultLogic.isPanelDestination(
                automations.first(where: { $0.id == automationId })?.resultsTo
            ) {
                // Panel results stay on the detail / row; skip the extra toast.
            } else if kind == .failed {
                toast("运行失败：\(updated.error ?? updated.runId)")
            } else {
                toast("运行 \(kind.label)")
            }
        } catch let IPCError.remote(msg, _) {
            var state = AutomationPendingConfirmPanelState(run: run)
            state.applyFailure(remoteMessage: msg)
            automationConfirmError = state.errorMessage
            automationConfirmShowRerun = state.showRerun
            toast(state.errorMessage ?? msg)
        } catch {
            automationConfirmError = error.localizedDescription
            automationConfirmShowRerun = true
            toast(error.localizedDescription)
        }
    }

    func runAutomation(id: String) async {
        if AutomationLatestRuns.isRunDisabled(latest: automationLatestRuns[id], globalBusy: automationBusy) {
            toast("该自动化正在运行中")
            return
        }
        automationBusy = true
        // Optimistic running marker so the row disables duplicate runs.
        automationLatestRuns[id] = AutomationLatestRunSummary(
            automationId: id,
            runId: "pending",
            status: "running",
            triggeredAt: UInt64(Date().timeIntervalSince1970 * 1000),
            error: nil,
            outputSummary: nil
        )
        notify()
        let runIdPoll = Task { @MainActor in
            try? await Task.sleep(nanoseconds: 250_000_000)
            guard !Task.isCancelled else { return }
            await self.refreshAutomationLatestRuns()
            if self.automationRunsDetailId == id {
                await self.refreshAutomationRunSlice(id: id)
            }
        }
        defer {
            runIdPoll.cancel()
            automationBusy = false
            notify()
        }
        do {
            let run: AutomationRunView = try await client.call(
                "automation_run",
                params: ["id": id, "manual": true],
                as: AutomationRunView.self
            )
            let kind = AutomationRunStatusKind.from(status: run.status)
            let out = AutomationRunDetailFormatting.outputLine(
                calls: run.capabilityCalls,
                outputSummary: run.outputSummary
            )
            let resultsTo = automations.first(where: { $0.id == id })?.resultsTo
            // Panel results stay on the automation row; skip the toast so the
            // list remains interactive and nothing extra pops up.
            if !AutomationPanelResultLogic.isPanelDestination(resultsTo), kind != .cancelled {
                if kind == .failed {
                    toast("运行失败：\(run.error ?? out ?? run.runId)")
                } else {
                    toast("运行 \(kind.label)：\(out ?? run.error ?? run.runId)")
                }
            }
            await refreshAutomations()
            if automationRunsDetailId == id {
                await loadAutomationRuns(id: id)
            }
        } catch {
            toast(error.localizedDescription)
            await refreshAutomationLatestRuns()
        }
    }

    func cloneAutomation(id: String) async {
        guard let source = automations.first(where: { $0.id == id }) else {
            toast(AutomationCloneLogic.missingSourceMessage)
            return
        }
        guard !automationBusy else {
            toast("正在处理自动化，请稍后再复制")
            return
        }
        automationBusy = true
        notify()
        defer { automationBusy = false; notify() }
        do {
            let params = AutomationCloneLogic.createParams(
                from: source,
                existingNames: automations.map(\.name)
            )
            let created: AutomationView = try await client.call(
                "automation_create",
                params: params,
                as: AutomationView.self
            )
            await refreshAutomations()
            guard automations.contains(where: { $0.id == created.id }) else {
                toast("复制自动化失败：列表里没有出现新副本")
                return
            }
            if let idx = automations.firstIndex(where: { $0.id == created.id }) {
                automationSelectedIndex = idx
            }
            highlightClonedAutomation(created.id)
            beginEditAutomation(id: created.id)
            toast("已复制为「\(created.name)」并暂停")
        } catch {
            toast(AutomationCloneLogic.userFacingError(error))
        }
    }

    private func highlightClonedAutomation(_ id: String) {
        automationHighlightClearWork?.cancel()
        automationHighlightedId = id
        let work = DispatchWorkItem { [weak self] in
            guard let self else { return }
            if self.automationHighlightedId == id {
                self.automationHighlightedId = nil
                self.notify()
            }
        }
        automationHighlightClearWork = work
        DispatchQueue.main.asyncAfter(
            deadline: .now() + AutomationCloneLogic.highlightDuration,
            execute: work
        )
    }

    func toggleAutomation(id: String, enabled: Bool) async {
        let method = enabled ? "automation_enable" : "automation_disable"
        do {
            let _: AutomationView = try await client.call(method, params: ["id": id], as: AutomationView.self)
            await refreshAutomations()
        } catch {
            toast(error.localizedDescription)
        }
    }

    func deleteAutomation(id: String) async {
        let deletedIndex = automations.firstIndex(where: { $0.id == id })
        let selectedBefore = automationSelectedIndex
        let countBefore = automations.count
        do {
            let _: [String: Bool] = try await client.call(
                "automation_delete",
                params: ["id": id],
                as: [String: Bool].self
            )
            await refreshAutomations()
        } catch {
            // Some envelopes return {ok:true}
            _ = try? await client.call("automation_delete", params: ["id": id], as: AnyCodable.self)
            await refreshAutomations()
        }
        // Clear overlays for the deleted row without sticky PanelDismissalState writes —
        // delete is a list mutation, not an explicit user dismiss of those surfaces.
        if AutomationListActionLogic.shouldClearRunsDetail(
            deletedId: id,
            openRunsDetailId: automationRunsDetailId
        ) {
            automationRunsDetailId = nil
            automationRunsDetail = []
            automationRunsFocusRunId = nil
        }
        if AutomationListActionLogic.shouldClearDraft(deletedId: id, editingId: automationEditingId) {
            clearAutomationDraftWithoutDismissal()
        }
        if let deletedIndex, !automations.contains(where: { $0.id == id }) {
            automationSelectedIndex = AutomationListActionLogic.selectionIndexAfterDelete(
                selectedIndex: selectedBefore,
                deletedIndex: deletedIndex,
                countBefore: countBefore
            )
        } else {
            automationSelectedIndex = SpotlightKeyboard.clampSelectionAllowingNone(
                automationSelectedIndex,
                count: automations.count
            )
        }
        if AutomationListActionLogic.shouldShowEmptyState(listCount: automations.count) {
            automationStatus = "暂无自动化"
        }
        notify()
    }

    /// Drop draft UI state without recording sticky dismissal (used when the edited item is deleted).
    private func clearAutomationDraftWithoutDismissal() {
        automationDraftPayload = nil
        automationDraftJSON = nil
        automationDraftSummary = nil
        automationDraftEventId = nil
        automationEditingId = nil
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
