import AppKit
import QuickbarKit
import SwiftUI

struct SettingsRootView: View {
    @ObservedObject var model: SettingsViewModel
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @State private var sidebarQuery = ""
    @State private var shortcutQuery = ""
    @FocusState private var sidebarSearchFocused: Bool
    @FocusState private var automationTimeoutFocused: Bool
    @State private var automationTimeoutWasFocused = false
    @State private var hoveredTab: SettingsTabId?
    @State private var highlightedSearchIDs: Set<String> = []
    @State private var searchScrollID: String?
    @State private var searchScrollGeneration = 0
    @State private var highlightClearWork: DispatchWorkItem?
    @State private var layoutStrategy = SettingsLayoutLogic.strategy(
        windowWidth: SettingsLayoutLogic.windowMinWidth
    )

    private var searchEntries: [SettingsSearchEntry] {
        let agents = (model.installedAgents + model.addableAgents).map {
            (id: $0.id, name: $0.name, detail: $0.commandPath ?? $0.detail ?? $0.id)
        }
        let engines = (model.installedEngines + model.addableEngines).map {
            (id: $0.id, name: $0.name, detail: $0.currentModel ?? $0.detail ?? $0.commandPath ?? $0.id)
        }
        let tools = model.tools.map {
            (id: $0.id, name: $0.name, description: $0.description ?? "", keywords: $0.keywords)
        }
        return SettingsSearchLogic.entries(agents: agents, engines: engines, tools: tools)
    }

    private var searchResult: SettingsSearchResult {
        SettingsSearchLogic.search(query: sidebarQuery, entries: searchEntries)
    }

    private var isSidebarSearching: Bool {
        !SettingsSearchLogic.tokens(in: sidebarQuery).isEmpty
    }

    private var filteredTabs: [SettingsTabId] {
        SettingsSearchLogic.visibleTabs(query: sidebarQuery, entries: searchEntries)
    }

    private func clearSidebarSearch() {
        highlightClearWork?.cancel()
        sidebarQuery = ""
        highlightedSearchIDs = []
        searchScrollID = nil
        sidebarSearchFocused = true
    }

    private func jumpToFirstSearchResult() {
        guard let tab = SettingsSearchLogic.firstResultTab(query: sidebarQuery, entries: searchEntries) else {
            return
        }
        if model.tab != tab {
            model.tab = tab
        }
        applySidebarSearch(jumpIfNeeded: false)
    }

    private func applySidebarSearch(jumpIfNeeded: Bool) {
        highlightClearWork?.cancel()
        let result = SettingsSearchLogic.search(query: sidebarQuery, entries: searchEntries)
        guard !result.isEmptyQuery else {
            highlightedSearchIDs = []
            searchScrollID = nil
            return
        }
        if jumpIfNeeded {
            let next = SettingsSearchLogic.tabAfterSearch(
                current: model.tab,
                query: sidebarQuery,
                entries: searchEntries
            )
            if next != model.tab {
                model.tab = next
            }
        }
        highlightedSearchIDs = Set(result.hits.map(\.id))
        if let hit = result.firstHit(on: model.tab) {
            revealSearchHit(hit)
            searchScrollID = hit.id
            searchScrollGeneration += 1
        } else {
            searchScrollID = nil
        }
        let work = DispatchWorkItem {
            highlightedSearchIDs = []
        }
        highlightClearWork = work
        DispatchQueue.main.asyncAfter(
            deadline: .now() + SettingsSearchLogic.highlightDuration,
            execute: work
        )
    }

    private func revealSearchHit(_ hit: SettingsSearchEntry) {
        if hit.expandAgentId != nil {
            let agentId = resolvedExpandAgentId(hit.expandAgentId)
            if let agentId, model.expandedAgentId != agentId {
                model.toggleExpandAgent(agentId)
            }
        }
        if hit.expandEngineId != nil {
            let engineId = resolvedExpandEngineId(hit.expandEngineId)
            if let engineId, model.expandedEngineId != engineId {
                model.toggleExpandEngine(engineId)
            }
        }
    }

    private func resolvedExpandAgentId(_ raw: String?) -> String? {
        guard let raw else { return nil }
        if raw != "*" { return raw }
        return model.installedAgents.first(where: { !$0.placeholder })?.id
            ?? model.installedAgents.first?.id
            ?? model.addableAgents.first?.id
    }

    private func resolvedExpandEngineId(_ raw: String?) -> String? {
        guard let raw else { return nil }
        if raw != "*" { return raw }
        return model.installedEngines.first(where: { !$0.placeholder })?.id
            ?? model.installedEngines.first?.id
            ?? model.addableEngines.first?.id
    }

    private func scrollToSearchHit(using proxy: ScrollViewProxy) {
        guard let id = searchScrollID else { return }
        DispatchQueue.main.async {
            proxy.scrollTo(id, anchor: .center)
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.08) {
            proxy.scrollTo(id, anchor: .center)
        }
    }

    /// Animate expand/collapse unless Reduce Motion is on (instant, no scroll shake).
    private func runExpandCollapse(_ updates: () -> Void) {
        if reduceMotion {
            var transaction = Transaction()
            transaction.disablesAnimations = true
            withTransaction(transaction, updates)
        } else {
            withAnimation(.easeInOut(duration: SettingsLogic.expandCollapseDuration), updates)
        }
    }

    private var expandCollapseTransition: AnyTransition {
        .opacity.combined(with: .scale(scale: 0.98, anchor: .top))
    }

    var body: some View {
        HStack(spacing: 0) {
            sidebar
                .frame(width: SettingsTheme.sidebarWidth)
                .frame(maxHeight: .infinity, alignment: .top)
                .layoutPriority(2)
            Rectangle()
                .fill(SettingsTheme.sidebarDivider)
                .frame(width: SettingsLayoutLogic.sidebarDividerWidth)
                .layoutPriority(2)
            contentPane
                .frame(minWidth: SettingsTheme.contentMinWidth, maxWidth: .infinity, maxHeight: .infinity)
                .layoutPriority(1)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(
            GeometryReader { geo in
                Color.clear
                    .preference(key: SettingsWindowWidthKey.self, value: geo.size.width)
            }
        )
        .onPreferenceChange(SettingsWindowWidthKey.self) { width in
            guard width > 0 else { return }
            let next = SettingsLayoutLogic.strategy(windowWidth: width)
            if next != layoutStrategy {
                layoutStrategy = next
            }
        }
        .ignoresSafeArea(.container, edges: .top)
        .background(SettingsTheme.contentBackground)
        .environment(\.settingsSearchHighlightIDs, highlightedSearchIDs)
        .onChange(of: sidebarQuery) { _ in
            applySidebarSearch(jumpIfNeeded: true)
        }
        .onChange(of: model.tab) { _ in
            guard isSidebarSearching else { return }
            searchScrollID = searchResult.firstHit(on: model.tab)?.id
            searchScrollGeneration += 1
        }
        .sheet(item: Binding(
            get: { model.editingTool.map(IdentifiableTool.init) },
            set: { if $0 == nil { model.cancelEdit() } }
        )) { wrap in
            ToolEditSheet(model: model, tool: wrap.tool)
        }
        .alert(
            "删除工具？",
            isPresented: Binding(
                get: { model.deletingTool != nil },
                set: { if !$0 { model.cancelDelete() } }
            )
        ) {
            Button("取消", role: .cancel) { model.cancelDelete() }
            Button("删除", role: .destructive) {
                Task { await model.performDelete() }
            }
        } message: {
            Text("将卸载 \(model.deletingTool?.id ?? "")。若可能，daemon 会保留备份。")
        }
    }

    // MARK: - Sidebar

    private var sidebar: some View {
        VStack(alignment: .leading, spacing: 0) {
            Color.clear.frame(height: SettingsTheme.trafficLightInset)

            sidebarSearch
                .padding(.horizontal, 12)
                .padding(.bottom, 12)

            appIdentity
                .padding(.horizontal, 12)
                .padding(.bottom, 10)

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    if filteredTabs.isEmpty {
                        sidebarEmptySearch
                    } else {
                        ForEach(filteredTabs) { tab in
                            sidebarRow(tab)
                        }
                    }
                }
                .padding(.horizontal, 8)
                .background(SettingsOverlayScrollConfigurator().allowsHitTesting(false))
            }

            Spacer(minLength: 8)

            VStack(alignment: .leading, spacing: 4) {
                if !model.status.isEmpty {
                    Text(model.status)
                        .font(.system(size: 11))
                        .foregroundStyle(model.statusError ? SettingsTheme.statusFailure : SettingsTheme.secondaryLabel)
                        .lineLimit(2)
                }
                Text("v\(model.version)")
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
            }
            .padding(.horizontal, 14)
            .padding(.bottom, 14)
        }
        .background(SettingsTheme.sidebarBackground)
    }

    private var sidebarSearch: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(SettingsTheme.secondaryLabel)
            TextField("搜索", text: $sidebarQuery)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .focused($sidebarSearchFocused)
                .onExitCommand {
                    clearSidebarSearch()
                }
                .onMoveCommand { direction in
                    if direction == .down {
                        jumpToFirstSearchResult()
                    }
                }
            if !sidebarQuery.isEmpty {
                Button {
                    clearSidebarSearch()
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                }
                .buttonStyle(.plain)
                .help("清除搜索")
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(SettingsTheme.secondaryButtonFill)
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
        .onExitCommand {
            clearSidebarSearch()
        }
    }

    private var sidebarEmptySearch: some View {
        let query = sidebarQuery.trimmingCharacters(in: .whitespacesAndNewlines)
        let suggestions = SettingsSearchLogic.suggestedKeywords(query: query, entries: searchEntries)
        return VStack(alignment: .leading, spacing: 8) {
            Text(SettingsSearchLogic.emptyMessage(query: query))
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .fixedSize(horizontal: false, vertical: true)
            if !suggestions.isEmpty {
                HStack(spacing: 6) {
                    ForEach(suggestions, id: \.self) { tag in
                        Button(tag) {
                            sidebarQuery = tag
                            sidebarSearchFocused = true
                        }
                        .buttonStyle(.plain)
                        .font(.system(size: 11))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 4)
                        .background(SettingsTheme.secondaryButtonFill)
                        .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                    }
                }
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 8)
    }

    private var appIdentity: some View {
        HStack(spacing: 10) {
            SettingsIconTile(systemName: "bolt.fill", style: .blue, size: 32, symbolSize: 14)
            VStack(alignment: .leading, spacing: 1) {
                Text("Quickbar")
                    .font(.system(size: 13, weight: .semibold))
                Text("本地工具托盘 · v\(model.version)")
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
            }
        }
        .padding(.horizontal, 4)
    }

    private func sidebarRow(_ tab: SettingsTabId) -> some View {
        let selected = model.tab == tab
        let hovered = hoveredTab == tab
        return Button {
            model.tab = tab
        } label: {
            HStack(spacing: 10) {
                SettingsIconTile(systemName: tab.navSymbol, style: tab.navStyle, size: 26, symbolSize: 12)
                Text(tab.navLabel)
                    .font(.system(size: 13, weight: selected ? .semibold : .regular))
                    .foregroundStyle(selected ? Color.primary : Color.primary.opacity(0.85))
                Spacer(minLength: 0)
                if isSidebarSearching {
                    Text("\(searchResult.count(for: tab))")
                        .font(.system(size: 11, weight: .semibold, design: .rounded))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 1)
                        .background(SettingsTheme.secondaryButtonFill)
                        .clipShape(Capsule())
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 6)
            .background(
                RoundedRectangle(cornerRadius: 8, style: .continuous)
                    .fill(selected ? SettingsTheme.selectionFill : (hovered ? SettingsTheme.rowHover : Color.clear))
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hovering in
            hoveredTab = hovering ? tab : (hoveredTab == tab ? nil : hoveredTab)
        }
    }

    // MARK: - Content

    private var contentPane: some View {
        VStack(spacing: 0) {
            Text(model.tab.navLabel)
                .font(.system(size: 15, weight: .semibold))
                .lineLimit(1)
                .frame(maxWidth: .infinity)
                .frame(height: 36)

            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        Color.clear
                            .frame(height: 0)
                            .id(SettingsScrollLogic.contentTopID)
                        Group {
                            if isSidebarSearching && !searchResult.hasHits {
                                sidebarEmptySearch
                                    .padding(.top, 8)
                            } else {
                                content
                            }
                        }
                            .padding(.leading, SettingsTheme.contentPadding)
                            .padding(.trailing, SettingsTheme.contentPadding + SettingsTheme.scrollGutter)
                            .padding(.bottom, 28)
                            .frame(maxWidth: SettingsTheme.contentMaxWidth, alignment: .leading)
                            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
                            .background(SettingsOverlayScrollConfigurator().allowsHitTesting(false))
                    }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .onChange(of: model.scrollResetGeneration) { _ in
                    proxy.scrollTo(SettingsScrollLogic.contentTopID, anchor: .top)
                }
                .onChange(of: searchScrollGeneration) { _ in
                    scrollToSearchHit(using: proxy)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    @ViewBuilder
    private var content: some View {
        switch model.tab {
        case .general: generalTab
        case .agents: agentsTab
        case .engines: enginesTab
        case .shortcuts: shortcutsTab
        case .tools: toolsTab
        case .deps: depsTab
        case .maintain: maintainTab
        }
    }

    // MARK: - General

    private var generalTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(title: "外观") {
                SettingsRow(
                    icon: "circle.lefthalf.filled",
                    style: .blueGray,
                    title: "主题",
                    showDivider: true,
                    trailingKind: .picker,
                    usableWidth: layoutStrategy.contentWidth
                ) {
                    Picker("", selection: Binding(
                        get: { model.themePreference },
                        set: { pref in Task { await model.setTheme(pref) } }
                    )) {
                        Text("跟随系统").tag(ThemePreference.followSystem)
                        Text("浅色").tag(ThemePreference.light)
                        Text("深色").tag(ThemePreference.dark)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .frame(width: layoutStrategy.trailingPickerWidth, alignment: .trailing)
                    .frame(maxWidth: layoutStrategy.trailingPickerWidth, alignment: .trailing)
                }
                .settingsSearchAnchor("general.theme")

                SettingsRow(
                    icon: "slider.horizontal.3",
                    style: .cyan,
                    title: "Spotlight 透明度",
                    showDivider: false,
                    trailingKind: .sliderCluster,
                    usableWidth: layoutStrategy.contentWidth
                ) {
                    HStack(spacing: 10) {
                        Slider(
                            value: Binding(
                                get: { model.spotlightOpacity },
                                set: { v in Task { await model.setOpacity(v) } }
                            ),
                            in: Double(SettingsLogic.opacityMin)...Double(SettingsLogic.opacityMax),
                            step: 1
                        )
                        .frame(width: layoutStrategy.sliderWidth)
                        Text("\(Int(model.spotlightOpacity))%")
                            .font(.system(size: 12, design: .monospaced))
                            .frame(width: 40, alignment: .trailing)
                    }
                }
                .settingsSearchAnchor("general.opacity")
            }

            SettingsSection(title: "AI 与语义") {
                SettingsToggleRow(
                    icon: "sparkles",
                    style: .purple,
                    title: "AI 建议",
                    subtitle: model.aiSuggestionsEnabled
                        ? "跟随下方默认模型（AgentProvider）"
                        : "关闭后仍可用搜索与本地语义重排",
                    isOn: Binding(
                        get: { model.aiSuggestionsEnabled },
                        set: { on in Task { await model.setAiEnabled(on) } }
                    ),
                    showDivider: true
                )
                .settingsSearchAnchor("general.ai")

                SettingsRow(
                    icon: "person.crop.circle",
                    style: .indigo,
                    title: "默认智能体",
                    showDivider: true,
                    trailingKind: .pickerNarrow,
                    usableWidth: layoutStrategy.contentWidth
                ) {
                    Picker("", selection: Binding(
                        get: { model.defaultAgentId },
                        set: { id in Task { await model.setDefaultAgentId(id) } }
                    )) {
                        ForEach(model.installedAgents.filter(\.enabled)) { agent in
                            Text(agent.name).tag(agent.id)
                        }
                        if model.installedAgents.filter(\.enabled).isEmpty {
                            Text("Pi").tag("pi")
                        }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .frame(alignment: .trailing)
                }
                .settingsSearchAnchor("general.defaultAgent")

                // 全局默认：模型 + 推理强度合成一行（右侧两个下拉相邻）。
                SettingsRow(
                    icon: "cpu",
                    style: .purple,
                    title: "默认模型",
                    showDivider: true,
                    trailingKind: .pickerPair,
                    usableWidth: layoutStrategy.contentWidth
                ) {
                    SettingsPickerPairCluster {
                        Picker("", selection: Binding(
                            get: { model.defaultLlmModel },
                            set: { id in Task { await model.setDefaultLlm(id) } }
                        )) {
                            if model.llmModels.isEmpty {
                                Text("自动（发现）").tag("")
                            }
                            ForEach(model.llmModels) { m in
                                Text(m.label + (m.available ? "" : "（不可用）")).tag(m.id)
                            }
                        }
                    } effortPicker: {
                        Picker("", selection: Binding(
                            get: { model.defaultEffort },
                            set: { v in Task { await model.setDefaultEffortValue(v) } }
                        )) {
                            ForEach(SettingsLogic.effortOptions, id: \.self) { opt in
                                Text(opt).tag(opt)
                            }
                        }
                    }
                    .help(defaultLlmCaption)
                }
                .settingsSearchAnchor("general.defaultModel")

                SettingsToggleRow(
                    icon: "brain.head.profile",
                    style: .indigo,
                    title: "本地语义重排",
                    subtitle: semanticSubtitle,
                    subtitleHelp: semanticSubtitleHelp,
                    isOn: Binding(
                        get: { model.semantic.enabled },
                        set: { v in Task { await model.setSemanticEnabled(v) } }
                    ),
                    showDivider: true
                )
                .settingsSearchAnchor("general.semantic")

                SettingsRow(
                    icon: "cube",
                    style: .teal,
                    title: "Embedding 模型",
                    subtitle: model.semantic.embeddingModel.isEmpty
                        ? "自动 · 在「模型引擎」中管理下载与切换"
                        : "\(model.semantic.embeddingModel) · 管理请到「模型引擎」",
                    showDivider: false
                ) {
                    Button("打开") {
                        model.tab = .engines
                        runExpandCollapse { model.toggleExpandEngine("ollama") }
                    }
                    .buttonStyle(SettingsSecondaryButtonStyle())
                }
                .settingsSearchAnchor("general.embedding")
            }

            SettingsSection(title: "模块默认模型", footnote: "各模块可跟随全局默认，或单独覆盖 AgentProvider + 模型。聊天行是新建会话的默认模型和强度，已有会话各自保存。") {
                moduleAgentRow(title: "AI 建议", module: "suggest", selection: $model.moduleSuggest, effort: $model.moduleSuggestEffort, showDivider: true)
                    .settingsSearchAnchor("general.module.suggest")
                moduleAgentRow(title: "聊天（新会话默认）", module: "chat", selection: $model.moduleChat, effort: $model.moduleChatEffort, showDivider: true)
                    .settingsSearchAnchor("general.module.chat")
                moduleAgentRow(title: "自动化", module: "automation", selection: $model.moduleAutomation, effort: $model.moduleAutomationEffort, showDivider: true)
                    .settingsSearchAnchor("general.module.automation")
                moduleAgentRow(title: "创建工具", module: "creator", selection: $model.moduleCreator, effort: $model.moduleCreatorEffort, showDivider: false)
                    .settingsSearchAnchor("general.module.creator")
            }

            SettingsSection(
                title: "自动化",
                footnote: "单次运行超过该时间会被终止。范围 30–3600 秒，保存后立即生效。"
            ) {
                SettingsRow(
                    icon: "timer",
                    style: .orange,
                    title: "单次运行超时",
                    subtitle: model.automationTimeoutNote.isEmpty
                        ? "单位：秒"
                        : model.automationTimeoutNote,
                    showDivider: false
                ) {
                    HStack(spacing: 6) {
                        TextField("600", text: $model.automationTimeoutDraft)
                            .textFieldStyle(.roundedBorder)
                            .font(.system(size: 12))
                            .frame(width: 64)
                            .multilineTextAlignment(.trailing)
                            .focused($automationTimeoutFocused)
                            .onSubmit {
                                Task { await model.commitAutomationTimeoutDraft(model.automationTimeoutDraft) }
                            }
                        Text("秒")
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                    }
                }
                .settingsSearchAnchor("general.timeout")
            }
            .onChange(of: automationTimeoutFocused) { focused in
                if !focused, automationTimeoutWasFocused {
                    Task { await model.commitAutomationTimeoutDraft(model.automationTimeoutDraft) }
                }
                automationTimeoutWasFocused = focused
            }

            SettingsSection(title: "命令行工具") {
                SettingsRow(
                    icon: "terminal.fill",
                    style: .blueGray,
                    title: "命令行工具",
                    subtitle: model.cliStatus.summary,
                    showDivider: false
                ) {
                    HStack(spacing: 8) {
                        if model.cliBusy {
                            ProgressView().controlSize(.small)
                        }
                        Button(model.cliStatus.installed ? "重新安装" : "安装命令行工具") {
                            Task { await model.installCLI() }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                        .disabled(model.cliBusy)
                    }
                }
                .settingsSearchAnchor("general.cli")
            }

            SettingsSection(title: "启动与更新") {
                SettingsToggleRow(
                    icon: "power",
                    style: .green,
                    title: "登录时启动 Quickbar",
                    isOn: Binding(
                        get: { model.autostart },
                        set: { v in Task { await model.setAutostart(v) } }
                    ),
                    showDivider: true
                )
                .settingsSearchAnchor("general.autostart")

                VStack(spacing: 0) {
                    SettingsRow(
                        icon: "arrow.triangle.2.circlepath",
                        style: .blue,
                        title: "当前版本",
                        subtitle: model.updateStatusError ? nil : (model.updateStatus.isEmpty ? nil : model.updateStatus),
                        showDivider: !model.updateStatus.isEmpty && model.updateStatusError
                    ) {
                        VStack(alignment: .trailing, spacing: 4) {
                            Text("v\(model.version)")
                                .font(.system(size: 12, design: .monospaced))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                            Button("检查更新…") {
                                model.checkUpdates()
                            }
                            .buttonStyle(SettingsPrimaryButtonStyle())
                            .disabled(model.updateBusy)
                        }
                    }
                    .settingsSearchAnchor("general.version")
                    if model.updateStatusError && !model.updateStatus.isEmpty {
                        Text(model.updateStatus)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.statusFailure)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(.horizontal, 14)
                            .padding(.bottom, 10)
                    }
                }
            }
        }
    }

    /// Tooltip for the merged default-model row: current effective model + source.
    private var defaultLlmCaption: String {
        guard let effective = model.defaultLlmEffective, !effective.isEmpty else {
            return "当前：无可用智能体模型"
        }
        if let source = model.defaultLlmSourceCaption {
            return "当前：\(effective)（\(source)）"
        }
        return "当前：\(effective)"
    }

    private var semanticSubtitle: String {
        SettingsLogic.semanticRerankSubtitle(
            provider: model.semantic.provider,
            resolvedModel: model.semantic.resolvedModel,
            keepAlive: model.semantic.keepAlive
        )
    }

    /// Full backend detail for the row tooltip.
    private var semanticSubtitleHelp: String {
        model.semantic.detail.isEmpty
            ? semanticSubtitle
            : "\(model.semantic.detail) · \(semanticSubtitle)"
    }

    private func shortcutRow(title: String, value: String, kind: SettingsViewModel.ShortcutKind, showDivider: Bool) -> some View {
        SettingsRow(icon: "keyboard", style: .blueGray, title: title, showDivider: showDivider) {
            HStack(spacing: 6) {
                SettingsKeycap(text: value)
                Button("记录") { model.recordingKind = kind }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Button("重置") { Task { await model.resetShortcut(kind: kind) } }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Button("清除") { Task { await model.clearShortcut(kind: kind) } }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
            }
        }
    }

    // MARK: - Shortcuts

    private var shortcutsTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            shortcutSearchBar

            let globalRows = filteredShortcutRows(globalShortcutRows)
            let fixedRows = filteredShortcutRows(fixedShortcutRows)

            if !globalRows.isEmpty {
                SettingsSection(
                    title: "全局快捷键",
                    footnote: "点击键帽重新录制，× 清除；右键可恢复默认。"
                ) {
                    ForEach(Array(globalRows.enumerated()), id: \.element.id) { idx, row in
                        shortcutRow(row, showDivider: idx < globalRows.count - 1)
                            .settingsSearchAnchor(row.searchId)
                    }
                }
            }

            if !fixedRows.isEmpty {
                SettingsSection(
                    title: "面板内快捷键",
                    footnote: "在 Quickbar 面板内生效，固定不可修改。"
                ) {
                    ForEach(Array(fixedRows.enumerated()), id: \.element.id) { idx, row in
                        shortcutRow(row, showDivider: idx < fixedRows.count - 1)
                            .settingsSearchAnchor(row.searchId)
                    }
                }
            }

            if globalRows.isEmpty && fixedRows.isEmpty {
                SettingsCard {
                    Text("没有匹配的快捷键")
                        .font(.system(size: 13))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(16)
                }
            }
        }
    }

    private var shortcutSearchBar: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass")
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(SettingsTheme.secondaryLabel)
            TextField("搜索快捷键", text: $shortcutQuery)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
            if !shortcutQuery.isEmpty {
                Button {
                    shortcutQuery = ""
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                }
                .buttonStyle(.plain)
                .help("清除搜索")
            }
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 7)
        .background(SettingsTheme.secondaryButtonFill)
        .clipShape(RoundedRectangle(cornerRadius: 8, style: .continuous))
    }

    private var globalShortcutRows: [ShortcutRowSpec] {
        [
            ShortcutRowSpec(
                id: "global-panel",
                searchId: "shortcuts.global.panel",
                title: "打开 Quickbar 面板",
                display: model.globalShortcut.isEmpty ? "" : model.globalShortcut,
                hasValue: !model.globalShortcut.isEmpty,
                kind: .global,
                compactDisplay: true,
                keywords: "全局 打开 面板 Spotlight 热键 shortcut"
            ),
            ShortcutRowSpec(
                id: "global-creator",
                searchId: "shortcuts.global.creator",
                title: "用 AI 创建工具",
                display: model.creatorShortcut.isEmpty ? "" : model.creatorShortcut,
                hasValue: !model.creatorShortcut.isEmpty,
                kind: .creator,
                compactDisplay: true,
                keywords: "全局 创建 工具 AI 热键 shortcut"
            ),
        ]
    }

    private let fixedShortcutRows: [ShortcutRowSpec] = [
        ShortcutRowSpec(
            id: "fixed-tabs",
            searchId: "shortcuts.fixed.tabs",
            title: "切换 工具 / 聊天 / 自动化 / 创建 / 历史",
            display: "⌘1–⌘5",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "标签 tab 切换 工具 聊天 自动化 创建 历史"
        ),
        ShortcutRowSpec(
            id: "fixed-refresh",
            searchId: "shortcuts.fixed.refresh",
            title: "刷新列表",
            display: "⌘R",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "刷新 reload 工具 历史"
        ),
        ShortcutRowSpec(
            id: "fixed-generate",
            searchId: "shortcuts.fixed.generate",
            title: "生成草稿（创建页）",
            display: "⌘↩",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "生成 草稿 创建 提交 enter return"
        ),
        ShortcutRowSpec(
            id: "fixed-automation-run",
            searchId: "shortcuts.fixed.automation",
            title: "立即运行选中自动化",
            display: "⌘↩",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "自动化 automation 立即运行 run now enter return"
        ),
        ShortcutRowSpec(
            id: "fixed-chat-send",
            searchId: "shortcuts.fixed.chat",
            title: "自然语言提交（聊天 / 自动化草稿）",
            display: "↩",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "聊天 chat 自动化 automation 草稿 发送 enter return 搜索 意图"
        ),
        ShortcutRowSpec(
            id: "fixed-move",
            searchId: "shortcuts.fixed.move",
            title: "选择上 / 下",
            display: "↑  ↓",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "选择 移动 方向键 up down"
        ),
        ShortcutRowSpec(
            id: "fixed-esc",
            searchId: "shortcuts.fixed.esc",
            title: "清空 / 返回 / 收起",
            display: "Esc",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "取消 退出 返回 清空 收起 escape"
        ),
        ShortcutRowSpec(
            id: "fixed-enter",
            searchId: "shortcuts.fixed.enter",
            title: "执行选中 / 重跑历史",
            display: "↩",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "回车 执行 重跑 历史 return enter"
        ),
        ShortcutRowSpec(
            id: "fixed-tab",
            searchId: "shortcuts.fixed.tab",
            title: "展开全部工具 / 采纳联想",
            display: "Tab ⇥",
            hasValue: true,
            kind: nil,
            compactDisplay: false,
            keywords: "展开 全部 联想 ghost tab"
        ),
    ]

    private func filteredShortcutRows(_ rows: [ShortcutRowSpec]) -> [ShortcutRowSpec] {
        let q = shortcutQuery.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return rows }
        return rows.filter { row in
            row.title.lowercased().contains(q)
                || row.display.lowercased().contains(q)
                || row.keywords.lowercased().contains(q)
        }
    }

    private func shortcutRow(_ row: ShortcutRowSpec, showDivider: Bool) -> some View {
        let conflict = row.kind.flatMap { model.shortcutConflictMessage(for: $0) }
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(hasIcon: false, hasTags: false, hasSubtitle: conflict != nil, hasTrailing: true)
        )
        return SettingsAlignedRow(metrics: metrics, showDivider: showDivider) {
            EmptyView()
        } textColumn: {
            VStack(alignment: .leading, spacing: 2) {
                Text(row.title)
                    .font(.system(size: 13, weight: .medium))
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(row.title)
                if let conflict {
                    Text(conflict)
                        .font(.system(size: 11, weight: .medium))
                        .foregroundStyle(Color.orange)
                        .lineLimit(1)
                }
            }
        } trailing: {
            shortcutChip(for: row)
        }
    }

    @ViewBuilder
    private func shortcutChip(for row: ShortcutRowSpec) -> some View {
        if let kind = row.kind {
            if model.recordingKind == kind {
                HStack(spacing: 6) {
                    Text("按下新的快捷键")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(Color.white)
                    Button {
                        model.recordingKind = nil
                    } label: {
                        Image(systemName: "xmark")
                            .font(.system(size: 9, weight: .bold))
                            .foregroundStyle(Color.white.opacity(0.85))
                    }
                    .buttonStyle(.plain)
                    .help("取消录制")
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(Color.accentColor)
                .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                .background(
                    ShortcutRecorderView(
                        onCapture: { accel in
                            Task { await model.applyRecordedShortcut(accel, kind: kind) }
                        },
                        onCancel: { model.recordingKind = nil }
                    )
                    .frame(width: 0, height: 0)
                )
            } else {
                HStack(spacing: 6) {
                    Button {
                        model.recordingKind = kind
                    } label: {
                        Text(row.hasValue ? shortDisplay(row.display, compact: row.compactDisplay) : "未设置")
                            .font(.system(size: 12, weight: .medium, design: .monospaced))
                            .foregroundStyle(row.hasValue ? Color.primary : SettingsTheme.secondaryLabel)
                    }
                    .buttonStyle(.plain)
                    .help("点击重新录制")

                    if row.hasValue {
                        Button {
                            Task { await model.clearShortcut(kind: kind) }
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 9, weight: .bold))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                        }
                        .buttonStyle(.plain)
                        .help("清除快捷键")
                    }
                    if model.shortcutConflictMessage(for: kind) != nil {
                        Button("恢复默认") {
                            Task { await model.resetShortcut(kind: kind) }
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.mini)
                        .help("恢复默认快捷键")
                    }
                }
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(SettingsTheme.secondaryButtonFill)
                .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(SettingsTheme.divider, lineWidth: 1)
                )
                .contextMenu {
                    Button("重置为默认") {
                        Task { await model.resetShortcut(kind: kind) }
                    }
                    if row.hasValue {
                        Button("清除快捷键") {
                            Task { await model.clearShortcut(kind: kind) }
                        }
                    }
                }
            }
        } else {
            Text(row.display)
                .font(.system(size: 12, weight: .medium, design: .monospaced))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .padding(.horizontal, 10)
                .padding(.vertical, 5)
                .background(SettingsTheme.inputFill)
                .clipShape(RoundedRectangle(cornerRadius: 7, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 7, style: .continuous)
                        .strokeBorder(SettingsTheme.divider, lineWidth: 1)
                )
        }
    }

    private func shortDisplay(_ display: String, compact: Bool) -> String {
        guard compact else { return display }
        let parts = display.split(separator: "+").map { part -> String in
            switch part.trimmingCharacters(in: .whitespaces).lowercased() {
            case "cmd", "command", "cmdorctrl", "commandorcontrol", "cmd/ctrl": return "⌘"
            case "ctrl", "control": return "⌃"
            case "shift": return "⇧"
            case "alt", "option": return "⌥"
            case "space": return "Space"
            case "enter", "return": return "↩"
            case "tab": return "⇥"
            case "esc", "escape": return "⎋"
            case "backspace", "delete": return "⌫"
            case "up": return "↑"
            case "down": return "↓"
            case "left": return "←"
            case "right": return "→"
            default: return String(part)
            }
        }
        return parts.joined()
    }

    // MARK: - Splash

    private var enginesTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(
                title: "已安装 / 已检测 \(model.detectedEnginesCount)",
                footnote: model.engineActionMessage.isEmpty
                    ? "管理本地模型服务（Splash / Ollama）；App AI 仍通过「智能体」调用。"
                    : model.engineActionMessage
            ) {
                SettingsRow(
                    icon: "arrow.clockwise",
                    style: .blue,
                    title: "刷新检测",
                    showDivider: !model.installedEngines.isEmpty || model.showEngineDetecting
                ) {
                    Button(model.showEngineDetecting ? "检测中…" : "刷新") {
                        Task { await model.refreshEnginesList(explicit: true) }
                    }
                    .buttonStyle(SettingsPrimaryButtonStyle())
                    .disabled(model.engineActionBusy)
                }
                .settingsSearchAnchor("engines.refresh")
                if model.showEngineDetecting && model.installedEngines.isEmpty {
                    Text("检测中…")
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(14)
                } else if model.engineProbePresentation == .empty {
                    Text("尚未检测到已安装引擎，可点击刷新或从下方添加。")
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(14)
                }
                ForEach(Array(model.installedEngines.enumerated()), id: \.element.id) { index, engine in
                    engineRow(engine, showDivider: index < model.installedEngines.count - 1)
                }
            }

            SettingsSection(title: "可添加 / 其他模型引擎") {
                ForEach(Array(model.addableEngines.enumerated()), id: \.element.id) { index, engine in
                    engineRow(engine, showDivider: index < model.addableEngines.count - 1)
                }
            }

            if model.pullBusy || !model.pullError.isEmpty {
                SettingsSection(title: "下载进度") {
                    if model.pullBusy {
                        SettingsPullProgressRow(progress: model.pullProgress)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 10)
                    } else if !model.pullError.isEmpty {
                        SettingsMonoBlock(
                            text: model.pullError,
                            maxHeight: 100,
                            isError: true,
                            compactLog: true
                        )
                        .padding(12)
                    }
                }
            }
        }
        .onAppear { model.onEnginesTabAppear() }
    }

    private func engineStatusBadge(_ engine: EngineProviderView) -> some View {
        settingsTag(
            EngineSettingsLogic.singleLineTag(SettingsLogic.runStateLabel(engine.runState)),
            foreground: engine.runState == "running" ? SettingsTheme.statusSuccess : SettingsTheme.secondaryLabel,
            filled: true
        )
    }

    private func engineMoreButton(_ engine: EngineProviderView) -> some View {
        let expanded = model.expandedEngineId == engine.id
        return Button {
            runExpandCollapse { model.toggleExpandEngine(engine.id) }
        } label: {
            HStack(spacing: 2) {
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .rotationEffect(.degrees(SettingsLogic.chevronRotationDegrees(expanded: expanded)))
                Image(systemName: "ellipsis.circle")
                    .font(.system(size: 14))
            }
            .foregroundStyle(SettingsTheme.secondaryLabel)
            .frame(minWidth: 28, minHeight: 22)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(expanded ? "收起参数配置" : "展开参数配置")
        .contextMenu {
            Button("重新检测") {
                Task { await model.refreshEnginesList() }
            }
            Button("复制诊断") {
                model.copyEngineDiagnostics(engine)
            }
            if engine.docsUrl != nil {
                Button("文档") {
                    model.openEngineDocs(engine)
                }
            }
        }
    }

    private func engineRow(_ engine: EngineProviderView, showDivider: Bool) -> some View {
        let detail = engine.currentModel ?? engine.detail ?? engine.commandPath ?? engine.id
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(
                hasIcon: true,
                hasTags: true,
                hasSubtitle: true,
                hasTrailing: true,
                hasTrailingMore: true
            )
        )
        return VStack(alignment: .leading, spacing: 0) {
            SettingsAlignedRow(metrics: metrics, showDivider: false) {
                SettingsGlyphIcon(systemName: engine.icon ?? "server.rack")
            } textColumn: {
                VStack(alignment: .leading, spacing: metrics.textStackSpacing) {
                    Text(engine.name)
                        .font(.system(size: 13, weight: .semibold))
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .help(engine.name)
                    engineTagRow(engine)
                    Text(EngineSettingsLogic.singleLineTag(detail, maxChars: 72))
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .help(detail)
                }
            } trailing: {
                HStack(spacing: SettingsLayoutLogic.trailingControlSpacing) {
                    Toggle("", isOn: Binding(
                        get: { engine.enabled },
                        set: { on in Task { await model.setEngineEnabled(id: engine.id, enabled: on) } }
                    ))
                    .toggleStyle(.switch)
                    .controlSize(.small)
                    .labelsHidden()
                    .disabled(engine.placeholder)
                    engineMoreButton(engine)
                }
            }

            if model.expandedEngineId == engine.id {
                Group {
                    SettingsRowDivider(leadingInset: metrics.dividerLeadingInset)
                    if engine.placeholder {
                        addableEngineExpanded(engine)
                    } else {
                        engineExpandedForm(engine)
                    }
                }
                .transition(expandCollapseTransition)
            }

            if showDivider {
                SettingsRowDivider(leadingInset: metrics.dividerLeadingInset)
            }
        }
        .settingsSearchAnchor("engines.provider.\(engine.id)")
    }

    private func addableEngineExpanded(_ engine: EngineProviderView) -> some View {
        VStack(alignment: .leading, spacing: SettingsTheme.formRowSpacing) {
            Text(engine.detail ?? "尚未接入完整适配器；检测到命令后可启用。")
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                Button("检测") {
                    Task { await model.refreshEnginesList() }
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.engineActionBusy || engine.id == "custom")
                if engine.docsUrl != nil {
                    Button("文档") {
                        model.openEngineDocs(engine)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, SettingsLayoutLogic.rowHorizontalPadding)
        .padding(.top, 8)
        .padding(.bottom, 10)
    }

    private func engineExpandedForm(_ engine: EngineProviderView) -> some View {
        VStack(alignment: .leading, spacing: SettingsTheme.formRowSpacing) {
            if engine.id == "splash" {
                formField("模型目录", searchId: "engines.form.modelsRoot") {
                    HStack(spacing: 6) {
                        Text(model.engineForm.modelsRoot.isEmpty ? "（未设置）" : model.engineForm.modelsRoot)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Button("选择") { Task { await model.pickEngineModelsDir() } }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                        Button("清除") { Task { await model.clearEngineModelsDir() } }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                }
                formField("Draft 目录", searchId: "engines.form.draftRoot") {
                    HStack(spacing: 6) {
                        Text(model.engineForm.draftRoot.isEmpty ? "（未设置）" : model.engineForm.draftRoot)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .lineLimit(1)
                            .frame(maxWidth: .infinity, alignment: .leading)
                        Button("选择") { Task { await model.pickEngineDraftDir() } }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                        Button("清除") { Task { await model.clearEngineDraftDir() } }
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                }
            }

            formField("命令", searchId: "engines.form.command") {
                TextField("可执行文件或命令名", text: $model.engineForm.command)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12))
                    .frame(maxWidth: .infinity)
            }

            // Full-width rows so port / Base URL share the same label→value
            // edge as 命令 (dual-column half-rows break that grid).
            formField("端口", searchId: "engines.form.port", fillControl: false) {
                TextField("端口", value: $model.engineForm.port, format: .number)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12))
                    .frame(width: SettingsLogic.formTimeoutFieldWidth)
                    .multilineTextAlignment(.trailing)
            }
            if engine.id == "ollama" {
                formField("Base URL", searchId: "engines.form.baseUrl") {
                    TextField("http://127.0.0.1:11434", text: $model.engineForm.baseUrl)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(size: 12))
                        .frame(maxWidth: .infinity)
                }
            }

            formField("额外参数", searchId: "engines.form.extraArgs") {
                TextField("空格分隔", text: $model.engineForm.extraArgs)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12))
                    .frame(maxWidth: .infinity)
            }

            formField("环境变量", searchId: "engines.form.env", alignment: .top) {
                TextEditor(text: $model.engineForm.envText)
                    .font(.system(size: 11, design: .monospaced))
                    .scrollContentBackground(.hidden)
                    .padding(4)
                    .frame(height: SettingsLogic.formEnvEditorHeight)
                    .background(SettingsTheme.inputFill)
                    .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 6, style: .continuous)
                            .stroke(SettingsTheme.divider, lineWidth: 0.5)
                    )
                    .frame(maxWidth: .infinity, alignment: .leading)
            }

            Toggle(isOn: Binding(
                get: { model.engineForm.autoStart },
                set: { on in
                    model.engineForm.autoStart = on
                    Task { await model.setEngineAutoStart(id: engine.id, autoStart: on) }
                }
            )) {
                Text("自动启动")
                    .font(.system(size: 12))
            }
            .toggleStyle(.switch)
            .controlSize(.small)
            .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
            .settingsSearchAnchor("engines.form.autoStart")

            HStack(spacing: 8) {
                Button("保存") {
                    Task { await model.saveExpandedEngineForm() }
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.engineActionBusy)
                Button("启动") {
                    Task { await model.runEngineAction(id: engine.id, action: "start") }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.engineActionBusy)
                Button("停止") {
                    Task { await model.runEngineAction(id: engine.id, action: "stop") }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.engineActionBusy)
                Button("重启") {
                    Task { await model.runEngineAction(id: engine.id, action: "restart") }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.engineActionBusy)
                Button("打开日志") {
                    model.openEngineLogs(engine)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                Spacer(minLength: 0)
            }
            .padding(.top, 4)
            .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())

            engineModelsSection(engine)
        }
        .padding(.horizontal, SettingsLayoutLogic.rowHorizontalPadding)
        .padding(.top, 8)
        .padding(.bottom, 10)
    }

    private func engineModelsSection(_ engine: EngineProviderView) -> some View {
        let models = model.engineModels[engine.id] ?? []
        let recommendedBlock = engine.id == "ollama"
            ? EngineModelActionLogic.filterRecommended(
                model.semantic.recommended,
                installedIds: EngineModelActionLogic.installedModelIds(from: models)
            )
            : .hidden
        return VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("模型")
                    .font(.system(size: 12, weight: .medium))
                Spacer()
                Button("刷新") {
                    Task { await model.refreshEngineModels(engine.id) }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.engineActionBusy)
            }
            .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())

            if models.isEmpty {
                Text(engine.id == "ollama" ? "暂无模型；可下方下载 embedding / chat 模型" : "未扫描到模型")
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                    .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
            } else {
                ForEach(models) { entry in
                    engineModelRow(engine: engine, entry: entry)
                }
            }

            if engine.id == "ollama" {
                recommendedEmbeddingBlock(recommendedBlock)
            }
        }
        .padding(.top, 6)
        .settingsSearchAnchor("engines.form.models")
    }

    @ViewBuilder
    private func engineModelRow(engine: EngineProviderView, entry: EngineModelView) -> some View {
        // Only `pullBusy` maps to 「下载中…」; engine actions still disable buttons below.
        let action = EngineModelActionLogic.rowAction(for: entry, isPulling: model.pullBusy)
        let controlsBusy = model.pullBusy || model.engineActionBusy
        HStack(alignment: .center, spacing: 8) {
            VStack(alignment: .leading, spacing: 4) {
                Text(EngineSettingsLogic.singleLineTag(entry.label, maxChars: 64))
                    .font(.system(size: 12))
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(entry.label)
                SettingsTagFlowLayout(spacing: SettingsTheme.tagRowSpacing) {
                    settingsTag(
                        EngineSettingsLogic.singleLineTag(entry.kind),
                        foreground: SettingsTheme.secondaryLabel,
                        filled: false
                    )
                    if entry.active {
                        Text("当前")
                            .font(.system(size: 9, weight: .semibold))
                            .foregroundStyle(SettingsTheme.switchTint)
                            .lineLimit(1)
                            .padding(.horizontal, 5)
                            .padding(.vertical, 1)
                            .overlay(Capsule().stroke(SettingsTheme.divider, lineWidth: 0.5))
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .frame(minHeight: SettingsTheme.tagRowHeight, alignment: .leading)
            }
            .frame(minWidth: 0, maxWidth: .infinity, alignment: .leading)
            .layoutPriority(0)
            switch action {
            case .current:
                EmptyView()
            case .switchModel:
                Button("切换") {
                    Task { await model.runEngineAction(id: engine.id, action: "switch", model: entry.id) }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(controlsBusy)
                .layoutPriority(2)
            case .download(let title):
                Button(title) {
                    Task {
                        if engine.id == "ollama" {
                            await model.pullModel(entry.id)
                        } else {
                            await model.runEngineAction(id: engine.id, action: "pull", model: entry.id)
                        }
                        await model.refreshEngineModels(engine.id)
                    }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(controlsBusy)
                .layoutPriority(2)
            case .downloading:
                Button("下载中…") {}
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(true)
                    .layoutPriority(2)
            case .missingLocal:
                Group {
                    Text("未下载")
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                    let openPath = entry.detail?.trimmingCharacters(in: .whitespacesAndNewlines)
                        ?? model.engineForm.modelsRoot
                    if !openPath.isEmpty {
                        Button("打开模型目录") {
                            model.openPath(openPath)
                        }
                        .buttonStyle(.bordered)
                        .controlSize(.small)
                    }
                }
                .layoutPriority(2)
            }
        }
        .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
    }

    @ViewBuilder
    private func recommendedEmbeddingBlock(_ block: RecommendedModelsBlock) -> some View {
        switch block {
        case .hidden:
            EmptyView()
        case .allInstalled:
            Text("推荐模型均已安装")
                .font(.system(size: 11))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
                .padding(.top, 4)
        case .downloadable(let pending):
            VStack(alignment: .leading, spacing: 6) {
                Text("推荐 Embedding（不会自动拉取）")
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                ForEach(pending) { rec in
                    Button("下载 \(rec.label)（\(rec.sizeHint)）") {
                        Task {
                            await model.pullModel(rec.id)
                            await model.refreshEngineModels("ollama")
                        }
                    }
                    .buttonStyle(SettingsSecondaryButtonStyle())
                    .disabled(model.pullBusy || model.engineActionBusy)
                }
            }
            .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
            .padding(.top, 4)
        }
    }

    // MARK: - Tools

    private var toolsTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(title: "目录") {
                if let dirs = model.toolsDirs {
                    SettingsPathRow(
                        icon: "house.fill",
                        style: .blue,
                        title: "家目录 tools",
                        path: dirs.homeDirDisplay.isEmpty ? dirs.homeDir : dirs.homeDirDisplay,
                        showClear: false,
                        openTitle: "打开",
                        showDivider: true,
                        onOpen: { model.openPath(dirs.homeDir) }
                    )
                    .settingsSearchAnchor("tools.home")
                    SettingsPathRow(
                        icon: "externaldrive.fill",
                        style: .teal,
                        title: "数据 tools",
                        path: dirs.dataDir,
                        showClear: false,
                        openTitle: "打开",
                        showDivider: true,
                        onOpen: { model.openPath(dirs.dataDir) }
                    )
                    .settingsSearchAnchor("tools.data")
                    SettingsPathRow(
                        icon: "shippingbox.fill",
                        style: .orange,
                        title: "内置 tools",
                        path: dirs.builtinDir,
                        showClear: false,
                        openTitle: "打开",
                        showDivider: false,
                        onOpen: { model.openPath(dirs.builtinDir) }
                    )
                    .settingsSearchAnchor("tools.builtin")
                }
            }

            SettingsSection(title: "工具管理") {
                Color.clear.frame(height: 0).settingsSearchAnchor("tools.manage")
                if model.tools.isEmpty {
                    Text("暂无工具")
                        .font(.system(size: 13))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(14)
                        .settingsSearchAnchor("tools.manage")
                } else {
                    ForEach(Array(model.tools.enumerated()), id: \.element.id) { index, tool in
                        toolManageRow(tool, showDivider: index < model.tools.count - 1)
                            .settingsSearchAnchor("tools.item.\(tool.id)")
                    }
                }
            }
        }
        .onAppear { model.onToolsTabAppear() }
    }

    private func toolManageRow(_ tool: ToolView, showDivider: Bool) -> some View {
        let editable = SettingsLogic.toolEditable(source: tool.source, editableFlag: tool.editable)
        let description = tool.description.flatMap { $0.isEmpty ? nil : $0 }
        // One muted line: id · description (full text in the tooltip).
        let detailLine = [tool.id, description].compactMap { $0 }.joined(separator: " · ")
        let tags = SettingsLogic.toolManageTags(tool)
        let usageCaption = model.toolUsageCaption(tool.id)
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(
                hasIcon: true,
                hasTags: false,
                hasSubtitle: true,
                hasTrailing: true,
                trailingKind: .buttonCluster
            )
        )
        return SettingsAlignedRow(metrics: metrics, showDivider: showDivider) {
            SettingsIconTile(
                systemName: toolSFSymbol(tool.iconGlyph),
                style: .blue
            )
        } textColumn: {
            VStack(alignment: .leading, spacing: metrics.textStackSpacing) {
                // Name + tags share one line: tags follow the name and the name
                // truncates first so chips never wrap onto a second row.
                HStack(spacing: SettingsTheme.tagRowSpacing) {
                    Text(tool.name)
                        .font(.system(size: 13, weight: .medium))
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .layoutPriority(1)
                        .help(tool.name)
                    ForEach(tags, id: \.self) { tag in
                        settingsTag(
                            EngineSettingsLogic.singleLineTag(tag),
                            foreground: SettingsTheme.secondaryLabel,
                            filled: false
                        )
                        .fixedSize()
                    }
                }
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
                Text(detailLine)
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(detailLine)
                Text(ToolUsageStatsLogic.truncatedCaption(usageCaption))
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .help(usageCaption)
            }
        } trailing: {
            HStack(spacing: SettingsLayoutLogic.trailingControlSpacing) {
                Button("编辑") { model.beginEdit(tool) }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(!editable)
                Button("删除") { model.confirmDelete(tool) }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(!editable)
                    .foregroundStyle(SettingsTheme.statusFailure)
            }
        }
    }

    private func toolSFSymbol(_ glyph: String?) -> String {
        // Tool glyphs are often emoji; tile always uses a stable SF Symbol.
        _ = glyph
        return "wrench.and.screwdriver.fill"
    }

    // MARK: - Deps

    private var depsTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(title: "环境依赖") {
                if let deps = model.deps {
                    depRow("Splash", "drop.fill", .purple, deps.splash, showDivider: true) {
                        if deps.splash.found {
                            Text("已安装")
                                .font(.system(size: 12))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                        } else {
                            Button("安装 Splash") {
                                Task { await model.installDep("splash") }
                            }
                            .buttonStyle(SettingsPrimaryButtonStyle())
                            .disabled(model.depsBusy || !deps.brew.found || !deps.platform.splashBrewSupported)
                        }
                    }
                    .settingsSearchAnchor("deps.splash")
                    depRow("Homebrew", "mug.fill", .orange, deps.brew, showDivider: true) {
                        if deps.brew.found {
                            Text("已安装")
                                .font(.system(size: 12))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                        }
                    }
                    .settingsSearchAnchor("deps.brew")
                    depRow("Node", "chevron.left.forwardslash.chevron.right", .green, deps.node, showDivider: true) {
                        if deps.node.found {
                            Text("已安装")
                                .font(.system(size: 12))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                        } else {
                            Button("安装 Node") { Task { await model.installDep("node") } }
                                .buttonStyle(SettingsSecondaryButtonStyle())
                                .disabled(model.depsBusy)
                        }
                    }
                    .settingsSearchAnchor("deps.node")
                    depRow("Deno", "hare.fill", .cyan, deps.deno, showDivider: true) {
                        if deps.deno.found {
                            Text("已安装")
                                .font(.system(size: 12))
                                .foregroundStyle(SettingsTheme.secondaryLabel)
                        } else {
                            Button("安装 Deno") { Task { await model.installDep("deno") } }
                                .buttonStyle(SettingsSecondaryButtonStyle())
                                .disabled(model.depsBusy)
                        }
                    }
                    .settingsSearchAnchor("deps.deno")
                    SettingsRow(icon: "wand.and.stars", style: .blue, title: "安装向导", showDivider: !model.depsOutput.isEmpty) {
                        Button("打开安装向导") { model.onOpenWizard?() }
                            .buttonStyle(SettingsSecondaryButtonStyle())
                    }
                    .settingsSearchAnchor("deps.wizard")
                    if !model.depsOutput.isEmpty {
                        SettingsMonoBlock(text: model.depsOutput, maxHeight: 140)
                            .padding(12)
                    }
                } else {
                    Text("正在检测…")
                        .font(.system(size: 13))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(14)
                }
            }
            if model.notificationPermissionDenied {
                SettingsSection(title: "通知") {
                    SettingsRow(
                        icon: "bell.slash.fill",
                        style: .orange,
                        title: "自动化完成通知",
                        subtitle: AutomationNotificationLogic.permissionDeniedHint,
                        showDivider: false,
                        hasTrailing: false
                    ) {
                        EmptyView()
                    }
                    .settingsSearchAnchor("deps.notifications")
                }
            }
        }
    }

    private func depRow<Trailing: View>(
        _ name: String,
        _ icon: String,
        _ style: SettingsIconStyle,
        _ probe: BinaryProbe,
        showDivider: Bool,
        @ViewBuilder trailing: @escaping () -> Trailing
    ) -> some View {
        let fmt = SettingsLogic.formatProbe(probe, missing: "未安装")
        return SettingsRow(
            icon: icon,
            style: style,
            title: name,
            subtitle: fmt.text,
            showDivider: showDivider
        ) {
            HStack(spacing: 8) {
                SettingsStatusDot(ok: fmt.ok)
                trailing()
            }
        }
    }

    // MARK: - Agents

    private func moduleAgentRow(
        title: String,
        module: String,
        selection: Binding<String>,
        effort: Binding<String>,
        showDivider: Bool
    ) -> some View {
        let allowed = model.moduleAllowedProviders(module)
        let options = SettingsLogic.moduleModelOptions(models: model.llmModels, allowedProviders: allowed)
        let follow = SettingsLogic.globalFollowLabel(agent: model.defaultAgentId, model: model.defaultLlmModel)
        return SettingsRow(
            icon: "arrow.triangle.branch",
            style: .teal,
            title: title,
            showDivider: showDivider,
            trailingKind: .pickerPair,
            usableWidth: layoutStrategy.contentWidth
        ) {
            // Model + reasoning effort on one line, hugging the right edge.
            SettingsPickerPairCluster {
                Picker("", selection: Binding(
                    get: { selection.wrappedValue },
                    set: { v in Task { await model.setModuleAgent(module: module, value: v) } }
                )) {
                    Text(follow).tag("follow")
                    ForEach(options.filter { !$0.id.isEmpty }) { m in
                        Text(m.label + (m.available ? "" : "（不可用）")).tag(m.id)
                    }
                }
            } effortPicker: {
                Picker("", selection: Binding(
                    get: { effort.wrappedValue },
                    set: { v in Task { await model.setModuleAgentEffort(module: module, effort: v) } }
                )) {
                    ForEach(SettingsLogic.effortOptions, id: \.self) { opt in
                        Text(opt).tag(opt)
                    }
                }
            }
        }
    }

    private func agentStatusBadge(_ agent: AgentProviderView) -> some View {
        settingsTag(
            EngineSettingsLogic.singleLineTag(SettingsLogic.detectStatusLabel(agent.detectStatus)),
            foreground: agent.available ? SettingsTheme.statusSuccess : SettingsTheme.secondaryLabel,
            filled: true
        )
    }

    @ViewBuilder
    private func engineTagRow(_ engine: EngineProviderView) -> some View {
        SettingsTagFlowLayout(spacing: SettingsTheme.tagRowSpacing) {
            engineStatusBadge(engine)
            if let version = engine.version, !version.isEmpty {
                settingsTag(
                    EngineSettingsLogic.singleLineTag(version),
                    foreground: SettingsTheme.secondaryLabel,
                    filled: false
                )
                .help(version)
            }
            if engine.port > 0 {
                settingsTag(
                    "端口 \(engine.port)",
                    foreground: SettingsTheme.secondaryLabel,
                    filled: false
                )
            }
            ForEach(engine.badges, id: \.self) { badge in
                settingsTag(
                    EngineSettingsLogic.singleLineTag(badge),
                    foreground: SettingsTheme.secondaryLabel,
                    filled: false
                )
                .help(badge)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(minHeight: SettingsTheme.tagRowHeight, alignment: .leading)
    }

    /// Agent chips for the name line: status / disabled / default / module badges,
    /// single line so the row stays two lines tall (name + command path).
    @ViewBuilder
    private func agentInlineTags(_ agent: AgentProviderView) -> some View {
        HStack(spacing: SettingsTheme.tagRowSpacing) {
            agentStatusBadge(agent)
            if !agent.enabled && !agent.placeholder {
                settingsTag("已禁用", foreground: SettingsTheme.secondaryLabel, filled: false)
            }
            if model.defaultAgentId == agent.id {
                settingsTag("默认", foreground: SettingsTheme.switchTint, filled: false)
            }
            ForEach(agent.badges, id: \.self) { badge in
                settingsTag(
                    EngineSettingsLogic.singleLineTag(badge),
                    foreground: SettingsTheme.secondaryLabel,
                    filled: false
                )
                .help(badge)
            }
        }
        .lineLimit(1)
        .fixedSize(horizontal: true, vertical: false)
    }

    @ViewBuilder
    private func agentTagRow(_ agent: AgentProviderView) -> some View {
        SettingsTagFlowLayout(spacing: SettingsTheme.tagRowSpacing) {
            agentStatusBadge(agent)
            if !agent.enabled && !agent.placeholder {
                settingsTag("已禁用", foreground: SettingsTheme.secondaryLabel, filled: false)
            }
            if model.defaultAgentId == agent.id {
                settingsTag(
                    "默认",
                    foreground: SettingsTheme.switchTint,
                    filled: false
                )
            }
            ForEach(agent.badges, id: \.self) { badge in
                settingsTag(
                    EngineSettingsLogic.singleLineTag(badge),
                    foreground: SettingsTheme.secondaryLabel,
                    filled: false
                )
                .help(badge)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .frame(minHeight: SettingsTheme.tagRowHeight, alignment: .leading)
    }

    /// Status / kind chips: always one line; truncate instead of wrapping.
    private func settingsTag(
        _ text: String,
        foreground: Color,
        filled: Bool
    ) -> some View {
        Text(text)
            .font(.system(size: filled ? 10 : 9, weight: filled ? .medium : .regular))
            .foregroundStyle(foreground)
            .lineLimit(1)
            .truncationMode(.tail)
            .padding(.horizontal, filled ? 6 : 5)
            .padding(.vertical, filled ? 2 : 1)
            .background {
                if filled {
                    RoundedRectangle(cornerRadius: 4, style: .continuous)
                        .fill(SettingsTheme.cardFill)
                } else {
                    Capsule().stroke(SettingsTheme.divider, lineWidth: 0.5)
                }
            }
            .accessibilityLabel(text)
    }

    private func agentMoreButton(_ agent: AgentProviderView) -> some View {
        let expanded = model.expandedAgentId == agent.id
        return Button {
            runExpandCollapse { model.toggleExpandAgent(agent.id) }
        } label: {
            HStack(spacing: 2) {
                Image(systemName: "chevron.down")
                    .font(.system(size: 9, weight: .semibold))
                    .rotationEffect(.degrees(SettingsLogic.chevronRotationDegrees(expanded: expanded)))
                Image(systemName: "ellipsis.circle")
                    .font(.system(size: 14))
            }
            .foregroundStyle(SettingsTheme.secondaryLabel)
            .frame(minWidth: 28, minHeight: 22)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(expanded ? "收起参数配置" : "展开参数配置")
        .contextMenu {
            Button("设为默认智能体") {
                Task { await model.setDefaultAgentId(agent.id) }
            }
            .disabled(agent.placeholder || !agent.enabled)
            Button("测试连接") {
                Task { await model.testAgent(agent.id) }
            }
            Button("重新检测") {
                Task { await model.probeAgent(agent.id) }
            }
            Button("复制诊断") {
                model.copyAgentDiagnostics(agent)
            }
            if agent.docsUrl != nil {
                Button("文档") {
                    model.openAgentDocs(agent)
                }
            }
        }
    }

    private func agentExpandedForm(_ agent: AgentProviderView) -> some View {
        VStack(alignment: .leading, spacing: SettingsTheme.formRowSpacing) {
            formField("命令", searchId: "agents.form.command") {
                TextField("可执行文件或命令名", text: $model.agentForm.command)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12))
                    .frame(maxWidth: .infinity)
            }

            // Keep 模型 / 推理强度 on the same full-width label→value grid as
            // 命令 / 额外参数. Dual-column pairing shifts 推理强度 into a right
            // half-row and breaks the vertical control edge.
            formField("模型", searchId: "agents.form.model") {
                Picker("", selection: $model.agentForm.defaultModel) {
                    Text("智能体默认").tag("")
                    ForEach(model.llmModels.filter { $0.id.hasPrefix("\(agent.id):") || agent.id == "pi" }) { m in
                        if !m.id.isEmpty {
                            Text(m.label).tag(m.id)
                        }
                    }
                }
                .labelsHidden()
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            formField("推理强度", searchId: "agents.form.effort") {
                Picker("", selection: $model.agentForm.defaultEffort) {
                    ForEach(SettingsLogic.effortOptions, id: \.self) { opt in
                        Text(opt).tag(opt)
                    }
                }
                .labelsHidden()
                .frame(maxWidth: .infinity, alignment: .leading)
            }

            formField("额外参数", searchId: "agents.form.extraArgs") {
                TextField("空格分隔", text: $model.agentForm.extraArgs)
                    .textFieldStyle(.roundedBorder)
                    .font(.system(size: 12))
                    .frame(maxWidth: .infinity)
            }

            formField("环境变量", searchId: "agents.form.env", alignment: .top) {
                VStack(alignment: .leading, spacing: 3) {
                    TextEditor(text: $model.agentForm.envText)
                        .font(.system(size: 11, design: .monospaced))
                        .scrollContentBackground(.hidden)
                        .padding(4)
                        .frame(height: SettingsLogic.formEnvEditorHeight)
                        .background(SettingsTheme.inputFill)
                        .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
                        .overlay(
                            RoundedRectangle(cornerRadius: 6, style: .continuous)
                                .stroke(SettingsTheme.divider, lineWidth: 0.5)
                        )
                    Text("KEY=VALUE 或 $ENV_REF；不落盘密钥")
                        .font(.system(size: 10))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }

            formField("超时", searchId: "agents.form.timeout") {
                HStack(spacing: 6) {
                    TextField("120", value: $model.agentForm.timeoutSecs, format: .number)
                        .textFieldStyle(.roundedBorder)
                        .font(.system(size: 12))
                        .frame(width: SettingsLogic.formTimeoutFieldWidth)
                        .multilineTextAlignment(.trailing)
                    Text("秒")
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                    Spacer(minLength: 0)
                }
            }

            formField("权限", searchId: "agents.form.permission") {
                Picker("", selection: Binding(
                    get: { model.permissionOverride(for: agent.id) },
                    set: { mode in
                        Task { await model.setAgentPermissionOverride(providerId: agent.id, mode: mode) }
                    }
                )) {
                    ForEach(AgentPermissionMode.providerOverrideOptions, id: \.self) { mode in
                        Text(mode.providerOverrideLabel).tag(mode)
                    }
                }
                .labelsHidden()
                .frame(maxWidth: .infinity, alignment: .leading)
                .disabled(model.agentPermissionsBusy)
            }

            HStack(spacing: 8) {
                Button("保存") {
                    Task { await model.saveExpandedAgentForm() }
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.agentActionBusy)
                Spacer(minLength: 8)
                Button("测试连接") {
                    Task { await model.testAgent(agent.id) }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.agentActionBusy)
                if agent.docsUrl != nil {
                    Button("文档") {
                        model.openAgentDocs(agent)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
                Button("设为默认") {
                    Task { await model.setDefaultAgentId(agent.id) }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(agent.placeholder || !agent.enabled)
            }
            .padding(.top, 4)
            .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())

            if agent.id == "pi", let pi = model.pi {
                let probe = SettingsLogic.formatProbe(pi.pi, missing: "未检测到 pi")
                let configLine = pi.splashConfigured
                    ? "已配置 Splash · \(pi.splashModelCount) 模型"
                    : (pi.modelsExists ? "models.json 存在但未配置 splash" : "尚未创建 models.json")
                VStack(alignment: .leading, spacing: 4) {
                    Text("\(probe.text) · \(configLine)")
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(2)
                    Button(model.piBusy ? "配置中…" : "配置 Pi Splash provider") {
                        Task { await model.configurePi() }
                    }
                    .buttonStyle(.plain)
                    .font(.system(size: 11))
                    .foregroundStyle(SettingsTheme.switchTint.opacity(model.piBusy ? 0.5 : 1))
                    .disabled(model.piBusy)
                    if !model.piMessage.isEmpty {
                        Text(model.piMessage)
                            .font(.system(size: 10))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .lineLimit(2)
                    }
                }
                .padding(.top, 2)
                .padding(.leading, SettingsLayoutLogic.formControlLeadingInset())
            }
        }
        .padding(.horizontal, SettingsLayoutLogic.rowHorizontalPadding)
        .padding(.top, 8)
        .padding(.bottom, 10)
    }

    private func formField<Content: View>(
        _ title: String,
        searchId: String? = nil,
        labelWidth: CGFloat = SettingsLayoutLogic.formLabelWidth,
        fillControl: Bool = true,
        alignment: VerticalAlignment = .center,
        @ViewBuilder content: () -> Content
    ) -> some View {
        let labelAlignment: Alignment =
            SettingsLayoutLogic.formLabelAlignment == .trailing ? .trailing : .leading
        let row = HStack(alignment: alignment, spacing: SettingsLayoutLogic.formLabelSpacing) {
            Text(title)
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .frame(width: labelWidth, alignment: labelAlignment)
                .padding(.top, alignment == .top ? 6 : 0)
            if fillControl {
                content()
                    .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                content()
            }
        }
        return Group {
            if let searchId {
                row.settingsSearchAnchor(searchId)
            } else {
                row
            }
        }
    }

    private func agentRow(_ agent: AgentProviderView, showDivider: Bool) -> some View {
        let detail = agent.commandPath ?? agent.detail ?? agent.id
        let metrics = SettingsLayoutLogic.rowMetrics(
            .init(
                hasIcon: true,
                hasTags: false,
                hasSubtitle: true,
                hasTrailing: true,
                hasTrailingMore: true
            )
        )
        return VStack(alignment: .leading, spacing: 0) {
            SettingsAlignedRow(metrics: metrics, showDivider: false) {
                SettingsGlyphIcon(systemName: agent.icon ?? "cpu")
            } textColumn: {
                VStack(alignment: .leading, spacing: metrics.textStackSpacing) {
                    HStack(spacing: SettingsTheme.tagRowSpacing) {
                        Text(agent.name)
                            .font(.system(size: 13, weight: .semibold))
                            .lineLimit(1)
                            .truncationMode(.tail)
                            .layoutPriority(1)
                            .help(agent.name)
                        agentInlineTags(agent)
                    }
                    .lineLimit(1)
                    Text(EngineSettingsLogic.singleLineTag(detail, maxChars: 72))
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .help(detail)
                }
            } trailing: {
                HStack(spacing: SettingsLayoutLogic.trailingControlSpacing) {
                    Toggle("", isOn: Binding(
                        get: { agent.enabled },
                        set: { on in Task { await model.setAgentEnabled(id: agent.id, enabled: on) } }
                    ))
                    .toggleStyle(.switch)
                    .controlSize(.small)
                    .labelsHidden()
                    .disabled(agent.placeholder)
                    agentMoreButton(agent)
                }
            }

            if model.expandedAgentId == agent.id {
                Group {
                    SettingsRowDivider(leadingInset: metrics.dividerLeadingInset)
                    if agent.placeholder {
                        addableAgentExpanded(agent)
                    } else {
                        agentExpandedForm(agent)
                    }
                }
                .transition(expandCollapseTransition)
            }

            if showDivider {
                SettingsRowDivider(leadingInset: metrics.dividerLeadingInset)
            }
        }
        .settingsSearchAnchor("agents.provider.\(agent.id)")
    }

    private func addableAgentExpanded(_ agent: AgentProviderView) -> some View {
        VStack(alignment: .leading, spacing: SettingsTheme.formRowSpacing) {
            Text(agent.detail ?? "尚未接入完整适配器；检测到命令后可启用。")
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 8) {
                Button("检测") {
                    Task { await model.probeAgent(agent.id) }
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.agentActionBusy || agent.id == "custom")
                if agent.docsUrl != nil {
                    Button("文档") {
                        model.openAgentDocs(agent)
                    }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                }
                if agent.id == "custom" {
                    Text("自定义 CLI 将在后续版本支持；请先使用已检测的智能体。")
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(2)
                }
                Spacer(minLength: 0)
            }
        }
        .padding(.horizontal, SettingsLayoutLogic.rowHorizontalPadding)
        .padding(.top, 8)
        .padding(.bottom, 10)
    }

    private var agentsTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(
                title: "权限",
                footnote: model.agentPermissionDefault == .own
                    ? AgentPermissionsLogic.ownModeEmphasis
                    : AgentPermissionsLogic.sectionFootnote
            ) {
                SettingsRow(
                    icon: "lock.shield",
                    style: .indigo,
                    title: "全局默认",
                    showDivider: false,
                    trailingKind: .custom(SettingsLogic.trailingPickerNarrowWidth + 40),
                    usableWidth: layoutStrategy.contentWidth
                ) {
                    Picker("", selection: Binding(
                        get: { model.agentPermissionDefault },
                        set: { mode in
                            Task { await model.setAgentPermissionDefault(mode) }
                        }
                    )) {
                        ForEach(AgentPermissionMode.globalOptions, id: \.self) { mode in
                            Text(mode.label).tag(mode)
                        }
                    }
                    .labelsHidden()
                    .frame(width: SettingsLogic.trailingPickerNarrowWidth + 40, alignment: .trailing)
                    .disabled(model.agentPermissionsBusy)
                }
                .settingsSearchAnchor("agents.permission")
                if !model.agentPermissionsError.isEmpty {
                    Text(model.agentPermissionsError)
                        .font(.system(size: 11))
                        .foregroundStyle(.orange)
                        .padding(.horizontal, 14)
                        .padding(.bottom, 8)
                }
            }

            SettingsSection(
                title: "已安装 \(model.detectedAgentsCount) 已检测",
                footnote: model.agentActionMessage.isEmpty ? "默认模型与模块覆盖请在「通用」中配置；此处只管理智能体 Provider。" : model.agentActionMessage
            ) {
                SettingsRow(icon: "arrow.clockwise", style: .blue, title: "刷新检测", showDivider: !model.installedAgents.isEmpty) {
                    Button(model.agentActionBusy ? "检测中…" : "刷新") {
                        Task { await model.refreshAgentsList() }
                    }
                    .buttonStyle(SettingsPrimaryButtonStyle())
                    .disabled(model.agentActionBusy)
                }
                .settingsSearchAnchor("agents.refresh")
                if model.installedAgents.isEmpty && !model.agentActionBusy {
                    Text(model.agentActionMessage.isEmpty ? "尚未检测到已安装智能体，可点击刷新或从下方添加。" : model.agentActionMessage)
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .padding(14)
                }
                ForEach(Array(model.installedAgents.enumerated()), id: \.element.id) { index, agent in
                    agentRow(agent, showDivider: index < model.installedAgents.count - 1)
                }
            }

            SettingsSection(title: "可添加 / 其他智能体") {
                ForEach(Array(model.addableAgents.enumerated()), id: \.element.id) { index, agent in
                    agentRow(agent, showDivider: index < model.addableAgents.count - 1)
                }
            }
        }
    }

    // MARK: - Maintain

    private var maintainTab: some View {
        VStack(alignment: .leading, spacing: SettingsTheme.sectionSpacing) {
            SettingsSection(
                title: "启动诊断 / 权限",
                footnote: model.startupGuidance == nil
                    ? "后台服务正常；可移除卷权限问题会显示在这里。"
                    : nil
            ) {
                if let guidance = model.startupGuidance {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(guidance.title)
                            .font(.system(size: 13, weight: .semibold))
                        Text(guidance.body)
                            .font(.system(size: 12))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(14)
                    if guidance.showOpenSettings || guidance.showRetryDaemon {
                        SettingsRowDivider()
                    }
                    if guidance.showOpenSettings {
                        SettingsActionRow(
                            icon: "externaldrive.fill.badge.checkmark",
                            style: .orange,
                            title: "打开可移除卷权限设置…",
                            actionTitle: "打开",
                            showDivider: guidance.showRetryDaemon
                        ) {
                            model.openPrivacySettingsFromGuidance()
                        }
                        .settingsSearchAnchor("maintain.volume")
                    }
                    if guidance.showRetryDaemon {
                        SettingsActionRow(
                            icon: "arrow.clockwise",
                            style: .blue,
                            title: "重试启动 daemon",
                            actionTitle: "重试",
                            showDivider: false
                        ) {
                            model.retryDaemonFromSettings()
                        }
                        .settingsSearchAnchor("maintain.retryDaemon")
                    }
                } else {
                    SettingsRow(
                        icon: "checkmark.seal.fill",
                        style: .green,
                        title: "后台服务正常",
                        subtitle: "无需额外权限操作",
                        showDivider: false,
                        hasTrailing: false
                    ) {
                        EmptyView()
                    }
                    .settingsSearchAnchor("maintain.daemon")
                }
            }

            SettingsSection(title: "目录与日志") {
                SettingsActionRow(icon: "folder.fill", style: .blue, title: "打开数据目录", actionTitle: "打开", showDivider: true) {
                    model.openPath(QuickbarPaths.dataDir().path)
                }
                .settingsSearchAnchor("maintain.dataDir")
                if let dirs = model.toolsDirs {
                    SettingsActionRow(icon: "house.fill", style: .teal, title: "打开家目录 tools", actionTitle: "打开", showDivider: true) {
                        model.openPath(dirs.homeDir)
                    }
                    .settingsSearchAnchor("maintain.homeTools")
                    SettingsActionRow(icon: "externaldrive.fill", style: .cyan, title: "打开数据 tools", actionTitle: "打开", showDivider: true) {
                        model.openPath(dirs.dataDir)
                    }
                    .settingsSearchAnchor("maintain.dataTools")
                }
                SettingsActionRow(icon: "doc.text.fill", style: .orange, title: "打开审计日志", actionTitle: "打开", showDivider: true) {
                    let path = QuickbarPaths.dataDir().appendingPathComponent("audit.jsonl").path
                    model.openPath(path)
                }
                .settingsSearchAnchor("maintain.audit")
                SettingsActionRow(icon: "terminal.fill", style: .blueGray, title: "打开 daemon 日志", actionTitle: "打开", showDivider: false) {
                    let path = QuickbarPaths.dataDir().appendingPathComponent("daemon.log").path
                    model.openPath(path)
                }
                .settingsSearchAnchor("maintain.daemonLog")
            }

            healthStatusSection

            if model.notificationDeniedHintVisible {
                SettingsSection(title: "通知") {
                    SettingsActionRow(
                        icon: "bell.slash.fill",
                        style: .orange,
                        title: NotificationPermissionLogic.deniedHint,
                        actionTitle: NotificationPermissionLogic.openSettingsTitle,
                        showDivider: false
                    ) {
                        model.openNotificationSettings()
                    }
                    .settingsSearchAnchor("maintain.notifications")
                }
            }

            SettingsSection(title: "诊断与维护") {
                SettingsActionRow(icon: "square.and.arrow.up", style: .blue, title: "导出诊断…", actionTitle: "导出", showDivider: true) {
                    Task { await model.exportDiagnostics() }
                }
                .settingsSearchAnchor("maintain.export")
                SettingsActionRow(icon: "chart.bar.xaxis", style: .green, title: "清零 usage stats", actionTitle: "清零", showDivider: true) {
                    Task { await model.clearStats() }
                }
                .settingsSearchAnchor("maintain.stats")
                SettingsActionRow(icon: "arrow.counterclockwise", style: .red, title: "重置偏好…", actionTitle: "重置", destructive: true, showDivider: true) {
                    Task { await model.resetPrefsConfirm() }
                }
                .settingsSearchAnchor("maintain.reset")
                SettingsActionRow(icon: "wand.and.stars", style: .purple, title: "重新运行向导", actionTitle: "打开", showDivider: false) {
                    model.onOpenWizard?()
                }
                .settingsSearchAnchor("maintain.wizard")
            }

            SettingsSection(title: "诊断信息") {
                VStack(alignment: .leading, spacing: 10) {
                    Text("指标")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                    SettingsMonoBlock(text: model.metricsText, maxHeight: 140)
                        .settingsSearchAnchor("maintain.metrics")
                    Text("权限")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                    SettingsMonoBlock(text: model.permissionsText, maxHeight: 120)
                        .settingsSearchAnchor("maintain.permissions")
                    Text("审计尾")
                        .font(.system(size: 12, weight: .medium))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                    SettingsMonoBlock(text: model.auditText, maxHeight: 160)
                        .settingsSearchAnchor("maintain.auditTail")
                }
                .padding(14)
            }
        }
        .onAppear { model.onMaintainTabAppear() }
    }

    @ViewBuilder
    private var healthStatusSection: some View {
        SettingsSection(title: HealthSummaryLogic.sectionTitle) {
            SettingsRow(
                icon: "arrow.clockwise",
                style: .blue,
                title: "刷新运行状态",
                showDivider: model.healthPresentation != .failed || model.hasCachedHealth
            ) {
                Button(model.healthRefreshing ? "刷新中…" : HealthSummaryLogic.refreshTitle) {
                    Task { await model.refreshHealth(explicit: true) }
                }
                .buttonStyle(SettingsPrimaryButtonStyle())
                .disabled(model.healthRefreshing)
            }
            .settingsSearchAnchor("maintain.health.refresh")
            switch model.healthPresentation {
            case .failed:
                VStack(alignment: .leading, spacing: 8) {
                    Text(HealthSummaryLogic.failedMessage)
                        .font(.system(size: 13, weight: .medium))
                    Button(HealthSummaryLogic.retryTitle) {
                        Task { await model.refreshHealth(explicit: true) }
                    }
                    .buttonStyle(SettingsSecondaryButtonStyle())
                }
                .padding(14)
            case .loading:
                Text("正在读取运行状态…")
                    .font(.system(size: 12))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                    .padding(14)
            case .showCached:
                if let display = model.healthDisplay {
                    healthSummaryBody(display)
                }
                if model.healthLastFetchFailed {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(HealthSummaryLogic.failedMessage)
                            .font(.system(size: 12))
                            .foregroundStyle(SettingsTheme.statusWarning)
                        Button(HealthSummaryLogic.retryTitle) {
                            Task { await model.refreshHealth(explicit: true) }
                        }
                        .buttonStyle(SettingsSecondaryButtonStyle())
                    }
                    .padding(14)
                }
            }
        }
    }

    @ViewBuilder
    private func healthSummaryBody(_ display: HealthSummaryDisplay) -> some View {
        healthValueRow(title: "daemon 版本", value: display.daemonVersion, showDivider: true)
            .settingsSearchAnchor("maintain.health.version")
        healthValueRow(title: "daemon pid", value: display.daemonPid, showDivider: true)
            .settingsSearchAnchor("maintain.health.pid")
        healthValueRow(title: "运行时长", value: display.daemonUptime, showDivider: true)
            .settingsSearchAnchor("maintain.health.uptime")
        healthValueRow(title: "数据库 schema", value: display.dbSchema, showDivider: true)
            .settingsSearchAnchor("maintain.health.schema")
        healthValueRow(title: "数据库大小", value: display.dbSize, showDivider: true)
            .settingsSearchAnchor("maintain.health.dbSize")
        ForEach(display.rowCounts, id: \.table) { row in
            healthValueRow(
                title: row.label,
                value: row.countText,
                showDivider: true
            )
        }
        healthValueRow(title: "已启用自动化", value: display.automationEnabled, showDivider: true)
        healthValueRow(
            title: "待确认",
            value: display.needsConfirmationText,
            valueColor: display.needsConfirmationHighlighted ? Color.orange : Color.primary,
            showDivider: true
        )
        healthValueRow(title: "过期待确认", value: display.expiredPending, showDivider: true)
        healthValueRow(
            title: "运行中",
            value: "\(model.healthSummary?.automation.runningCount ?? 0)",
            showDivider: true
        )
        healthValueRow(title: "最近运行", value: display.lastRunAt, showDivider: true)
        healthEngineRow(name: "Splash", dot: display.splashDot, showDivider: true)
        healthEngineRow(name: "Ollama", dot: display.ollamaDot, showDivider: true)
        healthValueRow(
            title: PanelOpenPerfLogic.latencyTitle,
            value: display.panelOpenLatency,
            showDivider: display.showProblemsBanner
        )
        .settingsSearchAnchor("maintain.health.latency")
        if display.showProblemsBanner {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(Array(display.problems.enumerated()), id: \.offset) { _, problem in
                    Text(problem)
                        .font(.system(size: 12))
                        .foregroundStyle(SettingsTheme.statusWarning)
                        .fixedSize(horizontal: false, vertical: true)
                        .help(problem)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(12)
            .background(SettingsTheme.statusWarning.opacity(0.16))
        }
    }

    private func healthValueRow(
        title: String,
        value: String,
        valueColor: Color = .primary,
        showDivider: Bool
    ) -> some View {
        SettingsRow(
            icon: "waveform.path.ecg",
            style: .teal,
            title: title,
            showDivider: showDivider,
            hasTrailing: true
        ) {
            Text(value)
                .font(.system(size: 12, design: .monospaced))
                .foregroundStyle(valueColor)
                .lineLimit(1)
                .truncationMode(.tail)
                .help(value)
        }
    }

    private func healthEngineRow(name: String, dot: HealthEngineDot, showDivider: Bool) -> some View {
        SettingsRow(
            icon: "circle.fill",
            style: .purple,
            title: name,
            showDivider: showDivider
        ) {
            HStack(spacing: 6) {
                Text(dot.glyph)
                    .font(.system(size: 12, weight: .semibold))
                    .foregroundStyle(engineDotColor(dot))
                Text(dot.label)
                    .font(.system(size: 12))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
            }
            .help("\(name) \(dot.label)")
        }
    }

    private func engineDotColor(_ dot: HealthEngineDot) -> Color {
        switch dot {
        case .running: return SettingsTheme.statusSuccess
        case .stopped: return SettingsTheme.secondaryLabel
        case .unknown: return SettingsTheme.statusWarning
        }
    }
}

private struct SettingsWindowWidthKey: PreferenceKey {
    static var defaultValue: CGFloat = 0
    static func reduce(value: inout CGFloat, nextValue: () -> CGFloat) {
        value = nextValue()
    }
}

private struct ShortcutRowSpec: Identifiable {
    let id: String
    let searchId: String
    let title: String
    let display: String
    let hasValue: Bool
    let kind: SettingsViewModel.ShortcutKind?
    let compactDisplay: Bool
    let keywords: String
}

private struct IdentifiableTool: Identifiable {
    let tool: ToolView
    var id: String { tool.id }
    init(tool: ToolView) { self.tool = tool }
}

private struct ToolEditSheet: View {
    @ObservedObject var model: SettingsViewModel
    let tool: ToolView

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("编辑 \(tool.id)")
                .font(.system(size: 16, weight: .semibold))

            SettingsTextField(title: "名称", text: $model.editName)
            SettingsTextField(title: "分组", text: $model.editGroup)
            SettingsTextField(title: "图标", text: $model.editIcon)
            SettingsTextField(title: "描述", text: $model.editDescription)
            SettingsTextField(title: "关键词", text: $model.editKeywords, placeholder: "逗号分隔")
            SettingsTextField(title: "别名", text: $model.editAliases, placeholder: "逗号分隔")

            if !model.editError.isEmpty {
                Text(model.editError)
                    .font(.system(size: 11))
                    .foregroundStyle(.red)
            }

            HStack {
                Spacer()
                Button("取消") { model.cancelEdit() }
                    .buttonStyle(SettingsSecondaryButtonStyle())
                Button("保存") { Task { await model.saveEdit() } }
                    .buttonStyle(SettingsPrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            }
            .padding(.top, 4)
        }
        .padding(20)
        .frame(width: 460)
        .background(SettingsTheme.contentBackground)
    }
}
