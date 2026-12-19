import AppKit
import QuickbarKit
import SwiftUI

private struct SettingsSearchHighlightIDsKey: EnvironmentKey {
    static let defaultValue: Set<String> = []
}

extension EnvironmentValues {
    var settingsSearchHighlightIDs: Set<String> {
        get { self[SettingsSearchHighlightIDsKey.self] }
        set { self[SettingsSearchHighlightIDsKey.self] = newValue }
    }
}

/// Marks a settings row so sidebar search can highlight and scroll to it.
struct SettingsSearchAnchorModifier: ViewModifier {
    let id: String
    @Environment(\.settingsSearchHighlightIDs) private var highlightedIDs

    func body(content: Content) -> some View {
        content
            .id(id)
            .background(
                highlightedIDs.contains(id)
                    ? Color.accentColor.opacity(0.16)
                    : Color.clear
            )
    }
}

extension View {
    func settingsSearchAnchor(_ id: String) -> some View {
        modifier(SettingsSearchAnchorModifier(id: id))
    }
}

/// Right-aligned trailing control rail. Single pickers, picker pairs, button
/// clusters, and switches all sit on this shared trailing anchor.
struct SettingsTrailingCluster<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        content()
            .fixedSize(horizontal: true, vertical: false)
    }
}

/// Model + effort pickers on one line: 6pt gap, effort in a reserved slot.
struct SettingsPickerPairCluster<ModelPicker: View, EffortPicker: View>: View {
    @ViewBuilder var modelPicker: () -> ModelPicker
    @ViewBuilder var effortPicker: () -> EffortPicker

    var body: some View {
        HStack(alignment: .center, spacing: SettingsLayoutLogic.pairPickerSpacing) {
            modelPicker()
                .labelsHidden()
                .fixedSize()
            effortPicker()
                .labelsHidden()
                .fixedSize()
                .frame(
                    width: SettingsLayoutLogic.effortPickerSlotWidth,
                    alignment: .trailing
                )
                .help("推理强度")
        }
        .fixedSize()
    }
}

/// Invisible AppKit probe that must never become the hit-test target.
/// SwiftUI's platform host otherwise stretches to the scroll document and
/// swallows wheel events before `NSScrollView` can move.
final class SettingsScrollChromeView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override var acceptsFirstResponder: Bool { false }
}

/// Forces AppKit overlay (floating) scrollers so scrollbar show/hide does not
/// change the content width and shove right-aligned controls sideways.
struct SettingsOverlayScrollConfigurator: NSViewRepresentable {
    func makeNSView(context: Context) -> NSView {
        let view = SettingsScrollChromeView(frame: .zero)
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
                let isDark = scroll.effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
                scroll.scrollerKnobStyle = isDark ? .light : .dark
                return
            }
            current = node.superview
        }
    }
}

struct SettingsIconTile: View {
    let systemName: String
    var style: SettingsIconStyle = .blue
    var size: CGFloat = SettingsLayoutLogic.iconColumnWidth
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

/// Tint glyph in the same fixed icon column as `SettingsIconTile` (agent / engine rows).
struct SettingsGlyphIcon: View {
    let systemName: String
    var size: CGFloat = SettingsLayoutLogic.iconColumnWidth

    var body: some View {
        Image(systemName: systemName)
            .font(.system(size: 13))
            .foregroundStyle(SettingsTheme.switchTint)
            .frame(width: size, height: size)
    }
}

/// Shared list-row chrome: icon vertically centered in the text stack
/// (title ± tags ± subtitle), trailing controls centered on the full row,
/// text column sharing one leading edge.
struct SettingsAlignedRow<Icon: View, TextColumn: View, Trailing: View>: View {
    var metrics: SettingsLayoutLogic.RowMetrics
    var showDivider: Bool = true
    @ViewBuilder var icon: () -> Icon
    @ViewBuilder var textColumn: () -> TextColumn
    @ViewBuilder var trailing: () -> Trailing

    var body: some View {
        VStack(spacing: 0) {
            // Full-width trailing rail: Spacer pins every cluster to the same
            // right edge, independent of reserved column width.
            ZStack {
                HStack(alignment: .center, spacing: metrics.iconSpacing) {
                    if metrics.iconColumnWidth > 0 {
                        // Stretch to the text-stack height, then center the tile —
                        // avoids title-band / `.top` pinning on multi-line rows.
                        icon()
                            .frame(width: metrics.iconColumnWidth, height: metrics.iconColumnWidth)
                            .frame(maxHeight: .infinity, alignment: .center)
                            .layoutPriority(2)
                    }
                    textColumn()
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(
                            .trailing,
                            metrics.trailingColumnWidth > 0
                                ? metrics.trailingColumnWidth + metrics.iconSpacing
                                : 0
                        )
                        .layoutPriority(0)
                }
                if metrics.trailingColumnWidth > 0 {
                    HStack(spacing: 0) {
                        Color.clear
                            .frame(maxWidth: .infinity)
                            .allowsHitTesting(false)
                        SettingsTrailingCluster {
                            trailing()
                        }
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .trailing)
                    .layoutPriority(2)
                }
            }
            .padding(.horizontal, metrics.horizontalPadding)
            .padding(.vertical, metrics.verticalPadding)
            .frame(minHeight: metrics.minHeight, alignment: .center)
            if showDivider {
                SettingsRowDivider(leadingInset: metrics.dividerLeadingInset)
            }
        }
    }
}

struct SettingsCard<Content: View>: View {
    @ViewBuilder var content: () -> Content

    var body: some View {
        VStack(spacing: 0) {
            content()
        }
        .background(SettingsTheme.cardFill)
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerCard, style: .continuous))
    }
}

struct SettingsRowDivider: View {
    var leadingInset: CGFloat = SettingsLayoutLogic.dividerLeadingInset(hasIcon: true)

    var body: some View {
        Rectangle()
            .fill(SettingsTheme.divider)
            .frame(height: 1)
            .padding(.leading, leadingInset)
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
            .padding(.horizontal, SettingsLayoutLogic.sectionTitleHorizontalPadding)
            SettingsCard(content: content)
        }
    }
}

struct SettingsRow<Trailing: View>: View {
    let icon: String
    var style: SettingsIconStyle = .blue
    let title: String
    var subtitle: String? = nil
    /// Tooltip text for the subtitle; defaults to the subtitle itself.
    var subtitleHelp: String? = nil
    var showDivider: Bool = true
    /// When false, no trailing column is reserved (e.g. status-only rows).
    var hasTrailing: Bool = true
    /// Explicit trailing column role (picker / buttons). Defaults to `.control`.
    var trailingKind: SettingsLayoutLogic.TrailingKind? = nil
    /// Live usable content width so picker reserves match the window.
    var usableWidth: CGFloat? = nil
    @ViewBuilder var trailing: () -> Trailing

    private var metrics: SettingsLayoutLogic.RowMetrics {
        SettingsLayoutLogic.rowMetrics(
            .init(
                hasIcon: true,
                hasTags: false,
                hasSubtitle: !(subtitle?.isEmpty ?? true),
                hasTrailing: hasTrailing,
                trailingKind: trailingKind
            ),
            usableWidth: usableWidth
        )
    }

    var body: some View {
        SettingsAlignedRow(metrics: metrics, showDivider: showDivider) {
            SettingsIconTile(systemName: icon, style: style)
        } textColumn: {
            VStack(alignment: .leading, spacing: metrics.textStackSpacing) {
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
                        .help(subtitleHelp ?? subtitle)
                }
            }
        } trailing: {
            trailing()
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
    /// Optional longer text for the subtitle tooltip (short subtitle, full help).
    var subtitleHelp: String? = nil
    @Binding var isOn: Bool
    var showDivider: Bool = true

    var body: some View {
        SettingsRow(
            icon: icon,
            style: style,
            title: title,
            subtitle: subtitle,
            subtitleHelp: subtitleHelp,
            showDivider: showDivider
        ) {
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
                .foregroundStyle(destructive ? SettingsTheme.statusFailure : Color.primary)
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

    private var trailingKind: SettingsLayoutLogic.TrailingKind {
        var buttons = 0
        if onOpen != nil { buttons += 1 }
        if onPick != nil { buttons += 1 }
        if showClear, onClear != nil { buttons += 1 }
        if buttons >= 3 { return .buttonClusterWide }
        if buttons >= 2 { return .buttonCluster }
        return .control
    }

    private var metrics: SettingsLayoutLogic.RowMetrics {
        SettingsLayoutLogic.rowMetrics(
            .init(
                hasIcon: true,
                hasTags: false,
                hasSubtitle: true,
                hasTrailing: true,
                trailingKind: trailingKind
            )
        )
    }

    var body: some View {
        SettingsAlignedRow(metrics: metrics, showDivider: showDivider) {
            SettingsIconTile(systemName: icon, style: style)
        } textColumn: {
            VStack(alignment: .leading, spacing: metrics.textStackSpacing) {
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
        } trailing: {
            HStack(spacing: SettingsLayoutLogic.trailingControlSpacing) {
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
            .background(SettingsTheme.secondaryButtonFill)
            .clipShape(RoundedRectangle(cornerRadius: 6, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 6, style: .continuous)
                    .strokeBorder(SettingsTheme.divider, lineWidth: 1)
            )
    }
}

struct SettingsSecondaryButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.system(size: 12, weight: .medium))
            .padding(.horizontal, 12)
            .padding(.vertical, 6)
            .background(SettingsTheme.secondaryButtonFill.opacity(configuration.isPressed ? 1 : 0.85))
            .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: SettingsTheme.cornerButton, style: .continuous)
                    .strokeBorder(SettingsTheme.divider, lineWidth: 1)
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
                .background(SettingsTheme.inputFill)
                .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous)
                        .strokeBorder(SettingsTheme.divider, lineWidth: 1)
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
                    .foregroundStyle(isError ? SettingsTheme.statusFailure : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.disabled)
            } else {
                Text(displayText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(isError ? SettingsTheme.statusFailure : SettingsTheme.secondaryLabel)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .textSelection(.enabled)
            }
        }
        .frame(maxHeight: maxHeight)
        .padding(10)
        .background(SettingsTheme.inputFill)
        .clipShape(RoundedRectangle(cornerRadius: SettingsTheme.cornerInput, style: .continuous))
    }
}

struct SettingsStatusDot: View {
    let ok: Bool

    var body: some View {
        Image(systemName: ok ? "checkmark.circle.fill" : "xmark.circle.fill")
            .foregroundStyle(ok ? SettingsTheme.statusSuccess : SettingsTheme.secondaryLabel)
            .font(.system(size: 16))
    }
}
