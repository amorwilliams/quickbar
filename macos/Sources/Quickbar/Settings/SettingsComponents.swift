import AppKit
import QuickbarKit
import SwiftUI

/// Forces AppKit overlay (floating) scrollers so scrollbar show/hide does not
/// change the content width and shove right-aligned controls sideways.
struct SettingsOverlayScrollConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = NSView(frame: .zero)
        view.isHidden = true
        DispatchQueue.main.async { Self.apply(from: view) }
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {
        DispatchQueue.main.async { Self.apply(from: nsView) }
    }

    private static func apply(from view: NSView) {
        var current: NSView? = view
        while let node = current {
            if let scroll = node as? NSScrollView {
                scroll.scrollerStyle = .overlay
                scroll.autohidesScrollers = true
                scroll.scrollerKnobStyle = .light
                return
            }
            current = node.superview
        }
    }
}

struct SettingsIconTile: View {
    let systemName: String
    var style: SettingsIconStyle = .blue
    var size: CGFloat = 28
    var symbolSize: CGFloat = 13

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: symbolSize, weight: .semibold))
            .foregroundStyle(.white)
            .frame(width: size, height: size)
            .background(style.gradient)
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerIcon, style: .continuous))
    }
}

struct SettingsCard<Content: View>: View {
    @Environment(\.colorScheme) private var colorScheme
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            content()
        }
        .background(SettingsTheme.cardBackground(for: colorScheme))
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerCard, style: .continuous))
    }
}

struct SettingsRowDivider: View {
    var body: some View {
        Rectangle()
            .fill(SettingsTheme.divider)
            .frame(height: 1)
            .padding(.leading, 44)
    }
}

struct SettingsSection<Content: View>: View {
    let title: String
    var footnote: String? = nil
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 12, weight: .medium))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                if let footnote, !footnote.isEmpty {
                    Text(footnote)
                        .font(.system(size: 11))
                        .foregroundStyle(SettingsTheme.secondaryLabel.opacity(0.85))
                }
            }
            .padding(.horizontal, 4)
            SettingsCard(content: content)
        }
    }
}

struct SettingsRow<Trailing: View>: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    var showDivider: Bool = true
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                SettingsIconTile(systemName: icon, style: style)
                    .layoutPriority(2)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .medium))
                        .lineLimit(1)
                        .truncationMode(.tail)
                        .help(title)
                    if let subtitle, !subtitle.isEmpty {
                        Text(subtitle)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .lineLimit(2)
                            .truncationMode(.tail)
                            .fixedSize(horizontal: false, vertical: true)
                            .help(subtitle)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .layoutPriority(0)
                trailing()
                    .layoutPriority(2)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 8)
            .frame(minHeight: SettingsTheme.rowMinHeight)
            if showDivider {
                SettingsRowDivider()
            }
        }
    }
}

/// Left-to-right wrapping layout for status / kind tags on their own row.
struct SettingsTagFlowLayout: Layout {
    var spacing: CGFloat = SettingsTheme.tagRowSpacing
    var lineSpacing: CGFloat = 4

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = arrange(in: proposal.width ?? .infinity, subviews: subviews)
        let width = proposal.width ?? rows.map(\.width).max() ?? 0
        let height = rows.reduce(CGFloat(0)) { partial, row in
            partial + row.height + (partial > 0 ? lineSpacing : 0)
        }
        return CGSize(width: width, height: max(height, SettingsTheme.tagRowHeight))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let rows = arrange(in: bounds.width, subviews: subviews)
        var y = bounds.minY
        var index = 0
        for row in rows {
            var x = bounds.minX
            for _ in 0..<row.count {
                let size = subviews[index].sizeThatFits(.unspecified)
                subviews[index].place(
                    at: CGPoint(x: x, y: y + (row.height - size.height) / 2),
                    proposal: ProposedViewSize(size)
                )
                x += size.width + spacing
                index += 1
            }
            y += row.height + lineSpacing
        }
    }

    private struct Row {
        var count: Int
        var width: CGFloat
        var height: CGFloat
    }

    private func arrange(in maxWidth: CGFloat, subviews: Subviews) -> [Row] {
        var rows: [Row] = []
        var current = Row(count: 0, width: 0, height: 0)
        for subview in subviews {
            let size = subview.sizeThatFits(.unspecified)
            let nextWidth = current.count == 0 ? size.width : current.width + spacing + size.width
            if current.count > 0, nextWidth > maxWidth {
                rows.append(current)
                current = Row(count: 1, width: size.width, height: size.height)
            } else {
                current.count += 1
                current.width = nextWidth
                current.height = max(current.height, size.height)
            }
        }
        if current.count > 0 {
            rows.append(current)
        }
        return rows
    }
}

/// Adaptive dual-column form row: stacks to a single column when the window is narrow.
struct SettingsAdaptiveFormColumns<Primary: View, Secondary: View>: View {
    var columns: SettingsLayoutLogic.FormColumns
    @ViewBuilder var primary: () -> Primary
    @ViewBuilder var secondary: () -> Secondary

    var body: some View {
        switch columns {
        case .two:
            HStack(alignment: .center, spacing: 12) {
                primary()
                    .frame(maxWidth: .infinity, alignment: .leading)
                secondary()
            }
        case .one:
            VStack(alignment: .leading, spacing: SettingsTheme.formRowSpacing) {
                primary()
                secondary()
            }
        }
    }
}

struct SettingsToggleRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    @Binding var isOn: Bool
    var showDivider: Bool = true

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            Toggle("", isOn: $isOn)
                .toggleStyle(.switch)
                .labelsHidden()
                .tint(SettingsTheme.switchTint)
        }
    }
}

struct SettingsActionRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    let actionTitle: String
    var actionDisabled: Bool = false
    var destructive: Bool = false
    var showDivider: Bool = true
    var action: () -> Void

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            Button(actionTitle, action: action)
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(actionDisabled)
                .foregroundStyle(destructive ? Color.red : Color.primary)
        }
    }
}

struct SettingsValueRow: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    let value: String
    var showChevron: Bool = false
    var showDivider: Bool = true

    var body: some View {
        SettingsRow(icon: icon, style: style, title: title, subtitle: subtitle, showDivider: showDivider) {
            HStack(spacing: 4) {
                Text(value)
                    .font(.system(size: 13))
                    .foregroundStyle(SettingsTheme.secondaryLabel)
                if showChevron {
                    Image(systemName: "chevron.right")
                        .font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(SettingsTheme.secondaryLabel.opacity(0.7))
                }
            }
        }
    }
}

struct SettingsPathRow: View {
    let icon: String
    var style: SettingsIconStyle = .teal
    let title: String
    var source: String? = nil
    let path: String
    var pickTitle: String = "选择…"
    var clearTitle: String = "清除"
    var showClear: Bool = true
    var openTitle: String? = nil
    var showDivider: Bool = true
    var onPick: (() -> Void)? = nil
    var onClear: (() -> Void)? = nil
    var onOpen: (() -> Void)? = nil

    var body: some View {
        VStack(spacing: 0) {
            HStack(alignment: .center, spacing: 12) {
                SettingsIconTile(systemName: icon, style: style)
                    .layoutPriority(2)
                VStack(alignment: .leading, spacing: 2) {
                    Text(title)
                        .font(.system(size: 13, weight: .medium))
                        .lineLimit(1)
                        .truncationMode(.tail)
                    if let source, !source.isEmpty {
                        Text(source)
                            .font(.system(size: 11))
                            .foregroundStyle(SettingsTheme.secondaryLabel)
                            .lineLimit(1)
                            .truncationMode(.tail)
                    }
                    Text(path)
                        .font(.system(size: 11, design: .monospaced))
                        .foregroundStyle(SettingsTheme.secondaryLabel)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .help(path)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .layoutPriority(0)
                HStack(spacing: 6) {
                    if let onOpen, let openTitle {
                        Button(openTitle, action: onOpen)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                    if let onPick {
                        Button(pickTitle, action: onPick)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                    if showClear, let onClear {
                        Button(clearTitle, action: onClear)
                            .buttonStyle(.bordered)
                            .controlSize(.small)
                    }
                }
                .layoutPriority(2)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)
            .frame(minHeight: SettingsTheme.rowMinHeight)
            if showDivider {
                SettingsRowDivider()
            }
        }
    }
}

struct SettingsKeycap: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.system(size: 12, weight: .medium, design: .monospaced))
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Color.primary.opacity(0.08))
            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
            )
    }
}

struct SettingsSecondaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12, weight: .medium))
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(Color.primary.opacity(configuration.isPressed ? 0.12 : 0.08))
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous)
                    .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
            )
    }
}

struct SettingsPrimaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12, weight: .semibold))
            .foregroundStyle(.white)
            .padding(.horizontal, 14)
            .padding(.vertical, 7)
            .background(Color.accentColor.opacity(configuration.isPressed ? 0.85 : 1))
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous))
    }
}

struct SettingsTextField: View {
    let title: String
    @Binding var text: String
    var placeholder: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(.system(size: 12, weight: .medium))
                .foregroundStyle(SettingsTheme.secondaryLabel)
            TextField(placeholder.isEmpty ? title : placeholder, text: $text)
                .textFieldStyle(.plain)
                .font(.system(size: 13))
                .padding(.horizontal, 10)
                .padding(.vertical, 8)
                .background(Color.primary.opacity(0.06))
                .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous)
                        .strokeBorder(Color.primary.opacity(0.12), lineWidth: 1)
                )
        }
    }
}

struct SettingsPullProgressRow: View {
    let progress: SettingsLogic.PullProgressSnapshot

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(progress.statusLabel)
                .font(.system(size: 12))
                .foregroundStyle(SettingsTheme.secondaryLabel)
                .lineLimit(1)
            if let fraction = progress.fraction {
                ProgressView(value: fraction)
                    .progressViewStyle(.linear)
            } else {
                ProgressView()
                    .progressViewStyle(.linear)
            }
        }
    }
}

struct SettingsMonoBlock: View {
    let text: String
    var maxHeight: CGFloat = 140
    var isError: Bool = false
    /// When true, show only a capped tail so huge pull logs cannot freeze SwiftUI.
    var compactLog: Bool = false

    private var displayText: String {
        if text.isEmpty { return "—" }
        if compactLog {
            return SettingsLogic.displayPullLog(text)
        }
        return text
    }

    var body: some View {
        ScrollView {
            // Full textSelection on huge pull logs stalls AppKit layout; disable for compact logs.
            if compactLog {
                Text(displayText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(isError ? Color.red : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.disabled)
            } else {
                Text(displayText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(isError ? Color.red : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.enabled)
            }
        }
        .frame(maxHeight: maxHeight)
        .padding(10)
        .background(Color.primary.opacity(0.05))
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
    }
}

struct SettingsStatusDot: View {
    let ok: Bool

    var body: some View {
        Image(systemName: ok ? "checkmark.circle.fill" : "xmark.circle.fill")
            .foregroundStyle(ok ? Color.green : Color.secondary)
            .font(.system(size: 16))
    }
}
