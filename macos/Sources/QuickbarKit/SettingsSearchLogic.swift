import Foundation

/// One searchable settings row: title, subtitle, and extra keywords.
public struct SettingsSearchEntry: Equatable, Sendable, Identifiable {
    public var id: String
    public var tab: SettingsTabId
    public var title: String
    public var subtitle: String
    public var keywords: [String]
    /// Expand this agent before scrolling to a nested form field.
    public var expandAgentId: String?
    /// Expand this engine before scrolling to a nested form field.
    public var expandEngineId: String?

    public init(
        id: String,
        tab: SettingsTabId,
        title: String,
        subtitle: String = "",
        keywords: [String] = [],
        expandAgentId: String? = nil,
        expandEngineId: String? = nil
    ) {
        self.id = id
        self.tab = tab
        self.title = title
        self.subtitle = subtitle
        self.keywords = keywords
        self.expandAgentId = expandAgentId
        self.expandEngineId = expandEngineId
    }

    public var haystack: String {
        ([title, subtitle] + keywords).joined(separator: " ")
    }
}

public struct SettingsSearchTabHit: Equatable, Sendable {
    public var tab: SettingsTabId
    public var count: Int

    public init(tab: SettingsTabId, count: Int) {
        self.tab = tab
        self.count = count
    }
}

public struct SettingsSearchResult: Equatable, Sendable {
    public var query: String
    public var hits: [SettingsSearchEntry]
    public var tabHits: [SettingsSearchTabHit]

    public init(query: String, hits: [SettingsSearchEntry], tabHits: [SettingsSearchTabHit]) {
        self.query = query
        self.hits = hits
        self.tabHits = tabHits
    }

    public var isEmptyQuery: Bool {
        SettingsSearchLogic.tokens(in: query).isEmpty
    }

    public var hasHits: Bool { !hits.isEmpty }

    public func count(for tab: SettingsTabId) -> Int {
        tabHits.first(where: { $0.tab == tab })?.count ?? 0
    }

    public func firstHit(on tab: SettingsTabId) -> SettingsSearchEntry? {
        hits.first(where: { $0.tab == tab })
    }
}

/// Pure settings-search matching, tab filtering, and empty-state copy.
public enum SettingsSearchLogic {
    public static let highlightDuration: TimeInterval = 1.5
    public static let suggestionLimit = 2

    /// Static rows that are always part of the settings window.
    public static let catalog: [SettingsSearchEntry] = SettingsSearchCatalog.entries

    public static func tokens(in query: String) -> [String] {
        query
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .split(whereSeparator: { $0.isWhitespace })
            .map { String($0).lowercased() }
            .filter { !$0.isEmpty }
    }

    /// Chinese tokens require the full query substring; English tokens match a word prefix.
    public static func tokenMatches(_ token: String, haystack: String) -> Bool {
        let needle = token.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !needle.isEmpty else { return true }
        let text = haystack.lowercased()
        if containsCJK(needle) {
            return text.contains(needle)
        }
        return englishWords(in: text).contains { $0.hasPrefix(needle) }
    }

    public static func matches(query: String, entry: SettingsSearchEntry) -> Bool {
        matches(query: query, haystack: entry.haystack + " " + entry.tab.label + " " + navLabel(for: entry.tab))
    }

    public static func matches(query: String, haystack: String) -> Bool {
        let parts = tokens(in: query)
        if parts.isEmpty { return true }
        return parts.allSatisfy { tokenMatches($0, haystack: haystack) }
    }

    public static func search(
        query: String,
        entries: [SettingsSearchEntry] = catalog
    ) -> SettingsSearchResult {
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if tokens(in: trimmed).isEmpty {
            return SettingsSearchResult(query: trimmed, hits: [], tabHits: [])
        }
        let hits = entries.filter { matches(query: trimmed, entry: $0) }
        var counts: [SettingsTabId: Int] = [:]
        for hit in hits {
            counts[hit.tab, default: 0] += 1
        }
        let tabHits = SettingsTabId.sidebarOrder.compactMap { tab -> SettingsSearchTabHit? in
            guard let count = counts[tab], count > 0 else { return nil }
            return SettingsSearchTabHit(tab: tab, count: count)
        }
        return SettingsSearchResult(query: trimmed, hits: hits, tabHits: tabHits)
    }

    /// Tabs shown in the sidebar. Empty query keeps every tab.
    public static func visibleTabs(
        query: String,
        entries: [SettingsSearchEntry] = catalog
    ) -> [SettingsTabId] {
        if tokens(in: query).isEmpty {
            return SettingsTabId.sidebarOrder
        }
        return search(query: query, entries: entries).tabHits.map(\.tab)
    }

    /// Stay on the current tab when it still has hits; otherwise jump to the first hit tab.
    public static func tabAfterSearch(
        current: SettingsTabId,
        query: String,
        entries: [SettingsSearchEntry] = catalog
    ) -> SettingsTabId {
        let result = search(query: query, entries: entries)
        if result.isEmptyQuery || result.tabHits.contains(where: { $0.tab == current }) {
            return current
        }
        return result.tabHits.first?.tab ?? current
    }

    public static func firstResultTab(
        query: String,
        entries: [SettingsSearchEntry] = catalog
    ) -> SettingsTabId? {
        search(query: query, entries: entries).tabHits.first?.tab
    }

    public static func emptyMessage(query: String) -> String {
        let shown = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return "没有找到「\(shown)」相关的设置"
    }

    /// Two suggestion chips taken from existing catalog tags.
    public static func suggestedKeywords(
        query: String,
        entries: [SettingsSearchEntry] = catalog,
        limit: Int = suggestionLimit
    ) -> [String] {
        let needle = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        var seen = Set<String>()
        var chinese: [String] = []
        var other: [String] = []
        for entry in entries {
            for raw in entry.keywords {
                let tag = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                guard !tag.isEmpty else { continue }
                let key = tag.lowercased()
                if key == needle || seen.contains(key) { continue }
                seen.insert(key)
                if containsCJK(tag) {
                    chinese.append(tag)
                } else {
                    other.append(tag)
                }
            }
        }
        return Array((chinese + other).prefix(limit))
    }

    public static func navLabel(for tab: SettingsTabId) -> String {
        switch tab {
        case .general: return "通用"
        case .agents: return "智能体"
        case .engines: return "模型引擎"
        case .shortcuts: return "快捷键"
        case .tools: return "工具"
        case .deps: return "依赖"
        case .maintain: return "维护"
        }
    }

    public static func containsCJK(_ text: String) -> Bool {
        text.unicodeScalars.contains { scalar in
            (0x4E00...0x9FFF).contains(scalar.value)
                || (0x3400...0x4DBF).contains(scalar.value)
                || (0xF900...0xFAFF).contains(scalar.value)
        }
    }

    public static func englishWords(in text: String) -> [String] {
        var words: [String] = []
        var current = ""
        for scalar in text.lowercased().unicodeScalars {
            if scalar.isASCII && CharacterSet.alphanumerics.contains(scalar) {
                current.unicodeScalars.append(scalar)
            } else if !current.isEmpty {
                words.append(current)
                current = ""
            }
        }
        if !current.isEmpty {
            words.append(current)
        }
        return words
    }
}

/// Canonical settings rows used by search and tests.
enum SettingsSearchCatalog {
    static let entries: [SettingsSearchEntry] = general + agents + engines + shortcuts + tools + deps + maintain

    private static let general: [SettingsSearchEntry] = [
        .init(id: "general.theme", tab: .general, title: "主题", subtitle: "跟随系统 浅色 深色", keywords: ["theme", "appearance", "外观", "dark", "light"]),
        .init(id: "general.opacity", tab: .general, title: "Spotlight 透明度", subtitle: "面板透明度", keywords: ["opacity", "transparent", "透明度", "spotlight"]),
        .init(id: "general.ai", tab: .general, title: "AI 建议", subtitle: "跟随下方默认模型（AgentProvider） 关闭后仍可用搜索与本地语义重排", keywords: ["ai", "suggest", "建议"]),
        .init(id: "general.defaultAgent", tab: .general, title: "默认智能体", subtitle: "AgentProvider", keywords: ["agent", "provider", "默认"]),
        .init(id: "general.defaultModel", tab: .general, title: "默认模型", subtitle: "全局默认模型与推理强度", keywords: ["model", "llm", "effort", "模型"]),
        .init(id: "general.semantic", tab: .general, title: "本地语义重排", subtitle: "Ollama embedding keep_alive", keywords: ["rerank", "semantic", "重排", "语义", "embedding"]),
        .init(id: "general.embedding", tab: .general, title: "Embedding 模型", subtitle: "自动 · 在「模型引擎」中管理下载与切换", keywords: ["embedding", "模型"]),
        .init(id: "general.module.suggest", tab: .general, title: "AI 建议", subtitle: "模块默认模型", keywords: ["module", "model", "模块", "模型"]),
        .init(id: "general.module.chat", tab: .general, title: "聊天（新会话默认）", subtitle: "模块默认模型", keywords: ["chat", "module", "model", "聊天", "模型"]),
        .init(id: "general.module.automation", tab: .general, title: "自动化", subtitle: "模块默认模型", keywords: ["automation", "module", "model", "模型"]),
        .init(id: "general.module.creator", tab: .general, title: "创建工具", subtitle: "模块默认模型", keywords: ["creator", "module", "model", "模型"]),
        .init(id: "general.timeout", tab: .general, title: "单次运行超时", subtitle: "单位：秒 单次运行超过该时间会被终止", keywords: ["timeout", "超时", "automation", "自动化"]),
        .init(id: "general.cli", tab: .general, title: "命令行工具", subtitle: "安装或重新安装 CLI", keywords: ["cli", "command", "命令行"]),
        .init(id: "general.autostart", tab: .general, title: "登录时启动 Quickbar", subtitle: "开机启动", keywords: ["autostart", "login", "启动"]),
        .init(id: "general.version", tab: .general, title: "当前版本", subtitle: "检查更新", keywords: ["update", "version", "更新", "版本"]),
    ]

    private static let agents: [SettingsSearchEntry] = [
        .init(id: "agents.permission", tab: .agents, title: "全局默认", subtitle: "智能体权限", keywords: ["permission", "权限", "安全"]),
        .init(id: "agents.refresh", tab: .agents, title: "刷新检测", subtitle: "检测已安装智能体", keywords: ["refresh", "detect", "刷新"]),
        .init(id: "agents.form.command", tab: .agents, title: "命令", subtitle: "智能体可执行文件或命令名", keywords: ["command", "cli"], expandAgentId: "*"),
        .init(id: "agents.form.model", tab: .agents, title: "模型", subtitle: "智能体默认模型", keywords: ["model", "llm", "模型"], expandAgentId: "*"),
        .init(id: "agents.form.effort", tab: .agents, title: "推理强度", subtitle: "智能体默认推理强度", keywords: ["effort", "reasoning"], expandAgentId: "*"),
        .init(id: "agents.form.extraArgs", tab: .agents, title: "额外参数", subtitle: "智能体启动参数", keywords: ["args", "参数"], expandAgentId: "*"),
        .init(id: "agents.form.env", tab: .agents, title: "环境变量", subtitle: "KEY=VALUE 或 $ENV_REF；不落盘密钥", keywords: ["env", "environment"], expandAgentId: "*"),
        .init(id: "agents.form.timeout", tab: .agents, title: "超时", subtitle: "智能体单次调用超时 单位秒 模型调用", keywords: ["timeout", "超时", "模型"], expandAgentId: "*"),
        .init(id: "agents.form.permission", tab: .agents, title: "权限", subtitle: "单个智能体权限覆盖", keywords: ["permission", "权限"], expandAgentId: "*"),
    ]

    private static let engines: [SettingsSearchEntry] = [
        .init(id: "engines.refresh", tab: .engines, title: "刷新检测", subtitle: "检测已安装模型引擎", keywords: ["refresh", "detect", "刷新"]),
        .init(id: "engines.form.modelsRoot", tab: .engines, title: "模型目录", subtitle: "Splash 模型存放路径", keywords: ["models", "directory", "模型"], expandEngineId: "splash"),
        .init(id: "engines.form.draftRoot", tab: .engines, title: "Draft 目录", subtitle: "Splash Draft 路径", keywords: ["draft", "directory"], expandEngineId: "splash"),
        .init(id: "engines.form.command", tab: .engines, title: "命令", subtitle: "引擎可执行文件或命令名", keywords: ["command"], expandEngineId: "*"),
        .init(id: "engines.form.port", tab: .engines, title: "端口", subtitle: "引擎监听端口", keywords: ["port", "端口"], expandEngineId: "*"),
        .init(id: "engines.form.baseUrl", tab: .engines, title: "Base URL", subtitle: "Ollama 服务地址", keywords: ["url", "ollama"], expandEngineId: "ollama"),
        .init(id: "engines.form.extraArgs", tab: .engines, title: "额外参数", subtitle: "引擎启动参数", keywords: ["args"], expandEngineId: "*"),
        .init(id: "engines.form.env", tab: .engines, title: "环境变量", subtitle: "引擎环境变量", keywords: ["env"], expandEngineId: "*"),
        .init(id: "engines.form.autoStart", tab: .engines, title: "自动启动", subtitle: "引擎随应用启动", keywords: ["autostart", "启动"], expandEngineId: "*"),
        .init(id: "engines.form.models", tab: .engines, title: "模型", subtitle: "引擎模型列表、下载与切换", keywords: ["model", "模型", "embedding"], expandEngineId: "*"),
    ]

    private static let shortcuts: [SettingsSearchEntry] = [
        .init(id: "shortcuts.global.panel", tab: .shortcuts, title: "打开 Quickbar 面板", keywords: ["全局", "打开", "面板", "Spotlight", "热键", "shortcut"]),
        .init(id: "shortcuts.global.creator", tab: .shortcuts, title: "用 AI 创建工具", keywords: ["全局", "创建", "工具", "AI", "热键", "shortcut"]),
        .init(id: "shortcuts.fixed.tabs", tab: .shortcuts, title: "切换 工具 / 聊天 / 自动化 / 创建 / 历史", keywords: ["标签", "tab", "切换", "工具", "聊天", "自动化", "创建", "历史"]),
        .init(id: "shortcuts.fixed.refresh", tab: .shortcuts, title: "刷新列表", keywords: ["刷新", "reload", "工具", "历史"]),
        .init(id: "shortcuts.fixed.generate", tab: .shortcuts, title: "生成草稿（创建页）", keywords: ["生成", "草稿", "创建", "提交", "enter", "return"]),
        .init(id: "shortcuts.fixed.automation", tab: .shortcuts, title: "立即运行选中自动化", keywords: ["自动化", "automation", "立即运行", "run", "now", "enter", "return"]),
        .init(id: "shortcuts.fixed.chat", tab: .shortcuts, title: "自然语言提交（聊天 / 自动化草稿）", keywords: ["聊天", "chat", "自动化", "automation", "草稿", "发送", "enter", "return", "搜索", "意图"]),
        .init(id: "shortcuts.fixed.move", tab: .shortcuts, title: "选择上 / 下", keywords: ["选择", "移动", "方向键", "up", "down"]),
        .init(id: "shortcuts.fixed.esc", tab: .shortcuts, title: "清空 / 返回 / 收起", keywords: ["取消", "退出", "返回", "清空", "收起", "escape"]),
        .init(id: "shortcuts.fixed.enter", tab: .shortcuts, title: "执行选中 / 重跑历史", keywords: ["回车", "执行", "重跑", "历史", "return", "enter"]),
        .init(id: "shortcuts.fixed.tab", tab: .shortcuts, title: "展开全部工具 / 采纳联想", keywords: ["展开", "全部", "联想", "ghost", "tab"]),
    ]

    private static let tools: [SettingsSearchEntry] = [
        .init(id: "tools.home", tab: .tools, title: "家目录 tools", subtitle: "打开家目录工具文件夹", keywords: ["home", "目录", "tools"]),
        .init(id: "tools.data", tab: .tools, title: "数据 tools", subtitle: "打开数据目录工具文件夹", keywords: ["data", "目录", "tools"]),
        .init(id: "tools.builtin", tab: .tools, title: "内置 tools", subtitle: "打开内置工具文件夹", keywords: ["builtin", "目录", "tools"]),
        .init(id: "tools.manage", tab: .tools, title: "工具管理", subtitle: "编辑或删除已安装工具", keywords: ["编辑", "删除", "manage"]),
    ]

    private static let deps: [SettingsSearchEntry] = [
        .init(id: "deps.splash", tab: .deps, title: "Splash", subtitle: "本地模型依赖", keywords: ["splash", "安装"]),
        .init(id: "deps.brew", tab: .deps, title: "Homebrew", subtitle: "包管理器", keywords: ["brew", "homebrew"]),
        .init(id: "deps.node", tab: .deps, title: "Node", subtitle: "Node 运行时", keywords: ["node", "runtime"]),
        .init(id: "deps.deno", tab: .deps, title: "Deno", subtitle: "Deno 运行时", keywords: ["deno", "runtime"]),
        .init(id: "deps.wizard", tab: .deps, title: "安装向导", subtitle: "打开安装向导", keywords: ["wizard", "向导", "安装"]),
        .init(id: "deps.notifications", tab: .deps, title: "自动化完成通知", subtitle: "系统通知权限", keywords: ["notification", "通知"]),
    ]

    private static let maintain: [SettingsSearchEntry] = [
        .init(id: "maintain.daemon", tab: .maintain, title: "后台服务正常", subtitle: "无需额外权限操作", keywords: ["daemon", "权限", "启动"]),
        .init(id: "maintain.volume", tab: .maintain, title: "打开可移除卷权限设置…", subtitle: "可移除卷权限", keywords: ["权限", "volume", "可移除卷"]),
        .init(id: "maintain.retryDaemon", tab: .maintain, title: "重试启动 daemon", subtitle: "重新拉起后台服务", keywords: ["daemon", "启动"]),
        .init(id: "maintain.dataDir", tab: .maintain, title: "打开数据目录", keywords: ["目录", "data"]),
        .init(id: "maintain.homeTools", tab: .maintain, title: "打开家目录 tools", keywords: ["目录", "tools"]),
        .init(id: "maintain.dataTools", tab: .maintain, title: "打开数据 tools", keywords: ["目录", "tools"]),
        .init(id: "maintain.audit", tab: .maintain, title: "打开审计日志", keywords: ["审计", "audit", "日志"]),
        .init(id: "maintain.daemonLog", tab: .maintain, title: "打开 daemon 日志", keywords: ["daemon", "日志", "log"]),
        .init(id: "maintain.health.refresh", tab: .maintain, title: "刷新运行状态", keywords: ["健康", "health", "运行状态"]),
        .init(id: "maintain.health.version", tab: .maintain, title: "daemon 版本", keywords: ["daemon", "版本"]),
        .init(id: "maintain.health.pid", tab: .maintain, title: "daemon pid", keywords: ["daemon", "pid"]),
        .init(id: "maintain.health.uptime", tab: .maintain, title: "运行时长", keywords: ["uptime"]),
        .init(id: "maintain.health.schema", tab: .maintain, title: "数据库 schema", keywords: ["schema", "数据库"]),
        .init(id: "maintain.health.dbSize", tab: .maintain, title: "数据库大小", keywords: ["数据库"]),
        .init(id: "maintain.health.latency", tab: .maintain, title: "面板打开延迟", keywords: ["latency", "延迟"]),
        .init(id: "maintain.notifications", tab: .maintain, title: "通知未授权，自动化完成通知不会出现", keywords: ["通知", "notification"]),
        .init(id: "maintain.export", tab: .maintain, title: "导出诊断…", keywords: ["诊断", "export"]),
        .init(id: "maintain.stats", tab: .maintain, title: "清零 usage stats", keywords: ["stats", "usage"]),
        .init(id: "maintain.reset", tab: .maintain, title: "重置偏好…", keywords: ["重置", "偏好", "reset"]),
        .init(id: "maintain.wizard", tab: .maintain, title: "重新运行向导", keywords: ["向导", "wizard"]),
        .init(id: "maintain.metrics", tab: .maintain, title: "指标", subtitle: "诊断信息", keywords: ["metrics", "诊断"]),
        .init(id: "maintain.permissions", tab: .maintain, title: "权限", subtitle: "诊断信息", keywords: ["permission", "权限", "诊断"]),
        .init(id: "maintain.auditTail", tab: .maintain, title: "审计尾", subtitle: "诊断信息", keywords: ["审计", "诊断"]),
    ]
}

public extension SettingsSearchLogic {
    /// Live agent / engine / tool rows merged on top of the static catalog.
    static func entries(
        agents: [(id: String, name: String, detail: String)] = [],
        engines: [(id: String, name: String, detail: String)] = [],
        tools: [(id: String, name: String, description: String, keywords: [String])] = []
    ) -> [SettingsSearchEntry] {
        var rows = catalog
        for agent in agents {
            rows.append(
                SettingsSearchEntry(
                    id: "agents.provider.\(agent.id)",
                    tab: .agents,
                    title: agent.name,
                    subtitle: agent.detail,
                    keywords: ["智能体", "agent", "模型", "超时", "timeout", "权限"]
                )
            )
        }
        for engine in engines {
            rows.append(
                SettingsSearchEntry(
                    id: "engines.provider.\(engine.id)",
                    tab: .engines,
                    title: engine.name,
                    subtitle: engine.detail,
                    keywords: ["引擎", "engine", "模型", "model"]
                )
            )
        }
        for tool in tools {
            rows.append(
                SettingsSearchEntry(
                    id: "tools.item.\(tool.id)",
                    tab: .tools,
                    title: tool.name,
                    subtitle: tool.description,
                    keywords: tool.keywords + ["工具", "tool"]
                )
            )
        }
        return rows
    }
}
