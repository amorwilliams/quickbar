import AppKit
import QuickbarKit
import SwiftUI

enum SettingsTheme {
    static let windowBackground = NSColor(calibratedRed: 0.10, green: 0.10, blue: 0.11, alpha: 1)
    static let sidebarBackground = Color.white.opacity(0.03)
    static let contentBackground = Color(nsColor: windowBackground)
    static let cardFill = Color.white.opacity(0.055)
    static let cardFillLight = Color(nsColor: .controlBackgroundColor)
    static let rowHover = Color.white.opacity(0.06)
    static let selectionFill = Color.white.opacity(0.12)
    static let divider = Color.white.opacity(0.08)
    static let sidebarDivider = Color.white.opacity(0.06)
    static let secondaryLabel = Color.secondary
    static let switchTint = Color.accentColor
    static let cornerCard: CGFloat = 12
    static let cornerIcon: CGFloat = 7
    static let cornerButton: CGFloat = 8
    static let cornerInput: CGFloat = 8
    static let sidebarWidth: CGFloat = SettingsLayoutLogic.sidebarWidth
    static let contentMaxWidth: CGFloat = SettingsLayoutLogic.contentMaxWidth
    static let contentMinWidth: CGFloat = SettingsLayoutLogic.windowMinWidth
        - SettingsLayoutLogic.sidebarWidth
        - SettingsLayoutLogic.sidebarDividerWidth
    static let trafficLightInset: CGFloat = 34
    static let rowMinHeight: CGFloat = SettingsLayoutLogic.rowMinHeight
    static let sectionSpacing: CGFloat = SettingsLayoutLogic.sectionSpacing
    static let contentPadding: CGFloat = SettingsLayoutLogic.contentPadding
    /// Stable trailing inset so right-aligned controls do not jump if a legacy
    /// scroller briefly participates in layout before overlay style applies.
    static let scrollGutter: CGFloat = SettingsLayoutLogic.scrollGutter
    static let formRowSpacing: CGFloat = SettingsLayoutLogic.formRowSpacing
    static let formGroupSpacing: CGFloat = SettingsLayoutLogic.formGroupSpacing
    static let agentRowVerticalPadding: CGFloat = SettingsLayoutLogic.rowVerticalPadding
    static let tagRowSpacing: CGFloat = SettingsLayoutLogic.tagRowSpacing
    static let tagRowHeight: CGFloat = SettingsLayoutLogic.tagRowHeight
    static let rowHorizontalPadding: CGFloat = SettingsLayoutLogic.rowHorizontalPadding
    static let sectionTitleHorizontalPadding: CGFloat = SettingsLayoutLogic.sectionTitleHorizontalPadding
    static let iconColumnWidth: CGFloat = SettingsLayoutLogic.iconColumnWidth
    static let iconSpacing: CGFloat = SettingsLayoutLogic.iconSpacing
    static let textStackSpacing: CGFloat = SettingsLayoutLogic.textStackSpacing

    static func cardBackground(for colorScheme: ColorScheme) -> Color {
        colorScheme == .dark ? cardFill : cardFillLight
    }
}

enum SettingsIconStyle: Hashable {
    case gray
    case blueGray
    case blue
    case indigo
    case purple
    case green
    case orange
    case cyan
    case red
    case teal

    var gradient: LinearGradient {
        let colors: [Color]
        switch self {
        case .gray:
            colors = [Color(red: 0.55, green: 0.55, blue: 0.58), Color(red: 0.42, green: 0.42, blue: 0.45)]
        case .blueGray:
            colors = [Color(red: 0.45, green: 0.52, blue: 0.62), Color(red: 0.32, green: 0.38, blue: 0.48)]
        case .blue:
            colors = [Color(red: 0.25, green: 0.55, blue: 0.95), Color(red: 0.15, green: 0.40, blue: 0.85)]
        case .indigo:
            colors = [Color(red: 0.40, green: 0.40, blue: 0.95), Color(red: 0.28, green: 0.28, blue: 0.78)]
        case .purple:
            colors = [Color(red: 0.68, green: 0.40, blue: 0.92), Color(red: 0.50, green: 0.28, blue: 0.78)]
        case .green:
            colors = [Color(red: 0.30, green: 0.78, blue: 0.48), Color(red: 0.18, green: 0.62, blue: 0.38)]
        case .orange:
            colors = [Color(red: 0.98, green: 0.58, blue: 0.28), Color(red: 0.90, green: 0.42, blue: 0.16)]
        case .cyan:
            colors = [Color(red: 0.30, green: 0.75, blue: 0.88), Color(red: 0.18, green: 0.58, blue: 0.75)]
        case .red:
            colors = [Color(red: 0.95, green: 0.35, blue: 0.35), Color(red: 0.82, green: 0.22, blue: 0.25)]
        case .teal:
            colors = [Color(red: 0.25, green: 0.72, blue: 0.68), Color(red: 0.15, green: 0.55, blue: 0.52)]
        }
        return LinearGradient(colors: colors, startPoint: .topLeading, endPoint: .bottomTrailing)
    }
}

extension SettingsTabId {
    var navLabel: String {
        switch self {
        case .general: return "通用"
        case .agents: return "智能体"
        case .engines: return "模型引擎"
        case .shortcuts: return "快捷键"
        case .tools: return "工具"
        case .deps: return "依赖"
        case .maintain: return "维护"
        }
    }

    var navSymbol: String {
        switch self {
        case .general: return "gearshape.fill"
        case .agents: return "cpu"
        case .engines: return "server.rack"
        case .shortcuts: return "keyboard.fill"
        case .tools: return "wrench.and.screwdriver.fill"
        case .deps: return "arrow.down.circle.fill"
        case .maintain: return "hammer.fill"
        }
    }

    var navStyle: SettingsIconStyle {
        switch self {
        case .general: return .blueGray
        case .agents: return .indigo
        case .engines: return .purple
        case .shortcuts: return .blue
        case .tools: return .blue
        case .deps: return .green
        case .maintain: return .orange
        }
    }

    var searchKeywords: [String] {
        switch self {
        case .general:
            return ["主题", "外观", "AI", "语义", "启动", "更新", "透明度", "Spotlight", "命令行", "默认模型"]
        case .agents:
            return ["智能体", "Agents", "Pi", "Claude", "Codex", "GPT", "provider", "models.json", "默认模型", "启用"]
        case .engines:
            return ["模型引擎", "Splash", "Ollama", "模型", "Draft", "目录", "日志", "启动", "停止", "Embedding", "llama.cpp", "MLX", "vLLM"]
        case .shortcuts:
            return ["快捷键", "热键", "shortcut", "面板", "创建", "录制"]
        case .tools:
            return ["工具", "目录", "编辑", "删除", "home", "builtin"]
        case .deps:
            return ["Splash", "Homebrew", "Node", "Deno", "安装", "依赖", "向导"]
        case .maintain:
            return ["日志", "诊断", "审计", "偏好", "向导", "metrics", "权限", "可移除卷", "daemon", "启动"]
        }
    }

    func matchesSearch(_ query: String) -> Bool {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        guard !q.isEmpty else { return true }
        if navLabel.lowercased().contains(q) { return true }
        if label.lowercased().contains(q) { return true }
        return searchKeywords.contains { $0.lowercased().contains(q) }
    }
}
