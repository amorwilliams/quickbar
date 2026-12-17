import AppKit
import QuickbarKit

final class ResultsTableView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private let scroll = NSScrollView()
    private let table = NSTableView()
    private var rows: [DisplayRow] = []
    var onActivate: ((DisplayRow) -> Void)?
    var onToggleGroup: ((String) -> Void)?
    var onToggleTool: ((String) -> Void)?
    var onSelectionChange: ((Int) -> Void)?
    var onCreateEmpty: (() -> Void)?

    struct DisplayRow: Equatable {
        enum Kind: Equatable {
            case group(name: String, collapsed: Bool, count: Int)
            case tool(ToolView, expanded: Bool)
            case action(ActionMatch)
            case empty(message: String, showCreate: Bool)
        }
        let kind: Kind

        var isSelectable: Bool {
            switch kind {
            case .action, .empty: return true
            default: return false
            }
        }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = false
        scroll.scrollerStyle = .overlay
        scroll.borderType = .noBorder
        scroll.autohidesScrollers = true

        table.headerView = nil
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.rowHeight = SpotlightHeight.rowHeight
        table.intercellSpacing = NSSize(width: 0, height: 2)
        table.style = .plain
        table.delegate = self
        table.dataSource = self
        let col = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("main"))
        col.width = 640
        table.addTableColumn(col)
        scroll.documentView = table
        addSubview(scroll)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        scroll.frame = bounds
    }

    func setRows(_ rows: [DisplayRow], selectedSelectableIndex: Int) {
        self.rows = rows
        table.reloadData()
        let selectable = rows.enumerated().filter { $0.element.isSelectable }.map(\.offset)
        guard !selectable.isEmpty else { return }
        let idx = min(max(0, selectedSelectableIndex), selectable.count - 1)
        let row = selectable[idx]
        table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
        table.scrollRowToVisible(row)
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
        switch rows[row].kind {
        case .group: return SpotlightHeight.groupHeaderHeight
        case .tool: return SpotlightHeight.toolHeaderHeight
        case .action: return SpotlightHeight.rowHeight
        case .empty: return 64
        }
    }

    func tableView(_ tableView: NSTableView, shouldSelectRow row: Int) -> Bool {
        rows[row].isSelectable
    }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        SpotlightTableRowView()
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let data = rows[row]
        switch data.kind {
        case .group(let name, let collapsed, let count):
            return groupCell(name: name, collapsed: collapsed, count: count)
        case .tool(let tool, let expanded):
            return toolCell(tool: tool, expanded: expanded)
        case .action(let match):
            return actionCell(match: match)
        case .empty(let message, let showCreate):
            return emptyCell(message: message, showCreate: showCreate)
        }
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        let row = table.selectedRow
        guard row >= 0 else { return }
        let selectable = rows.enumerated().filter { $0.element.isSelectable }.map(\.offset)
        if let idx = selectable.firstIndex(of: row) {
            onSelectionChange?(idx)
        }
        table.enumerateAvailableRowViews { rowView, _ in
            rowView.needsDisplay = true
        }
    }

    override func mouseDown(with event: NSEvent) {
        let loc = table.convert(event.locationInWindow, from: nil)
        let row = table.row(at: loc)
        guard row >= 0 else {
            super.mouseDown(with: event)
            return
        }
        let data = rows[row]
        switch data.kind {
        case .group(let name, _, _):
            onToggleGroup?(name)
        case .tool(let tool, _):
            onToggleTool?(tool.id)
        case .action:
            if event.clickCount >= 2 {
                onActivate?(data)
            } else {
                super.mouseDown(with: event)
            }
        case .empty(_, let showCreate):
            if showCreate, event.clickCount >= 1 {
                onCreateEmpty?()
            } else {
                super.mouseDown(with: event)
            }
        }
    }

    // MARK: - Cells

    private func groupCell(name: String, collapsed: Bool, count: Int) -> NSView {
        let wrap = NSView()
        let label = NSTextField(labelWithString: "\(collapsed ? "▸" : "▾")  \(name)  (\(count))")
        label.font = NSFont.systemFont(ofSize: 11, weight: .semibold)
        label.textColor = SpotlightTokens.muted
        label.translatesAutoresizingMaskIntoConstraints = false
        wrap.addSubview(label)
        NSLayoutConstraint.activate([
            label.leadingAnchor.constraint(equalTo: wrap.leadingAnchor, constant: 10),
            label.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
        ])
        return wrap
    }

    private func toolCell(tool: ToolView, expanded: Bool) -> NSView {
        let wrap = NSView()
        let icon = makeIconView(for: tool)
        icon.translatesAutoresizingMaskIntoConstraints = false
        let title = NSTextField(labelWithString: "\(expanded ? "▾" : "▸")  \(tool.name)")
        title.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        title.textColor = SpotlightTokens.text
        title.translatesAutoresizingMaskIntoConstraints = false
        let status = NSTextField(labelWithString: ActionSearch.shortStatus(of: tool))
        status.font = NSFont.systemFont(ofSize: 11)
        status.textColor = SpotlightTokens.muted
        status.translatesAutoresizingMaskIntoConstraints = false
        let dot = NSView()
        dot.wantsLayer = true
        dot.layer?.cornerRadius = 4
        dot.layer?.backgroundColor = statusColor(ActionSearch.statusKind(of: tool)).cgColor
        dot.translatesAutoresizingMaskIntoConstraints = false
        wrap.addSubview(icon)
        wrap.addSubview(title)
        wrap.addSubview(dot)
        wrap.addSubview(status)
        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(equalTo: wrap.leadingAnchor, constant: 10),
            icon.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: 22),
            icon.heightAnchor.constraint(equalToConstant: 22),
            title.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 8),
            title.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            dot.leadingAnchor.constraint(equalTo: title.trailingAnchor, constant: 8),
            dot.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            dot.widthAnchor.constraint(equalToConstant: 8),
            dot.heightAnchor.constraint(equalToConstant: 8),
            status.leadingAnchor.constraint(equalTo: dot.trailingAnchor, constant: 6),
            status.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            status.trailingAnchor.constraint(lessThanOrEqualTo: wrap.trailingAnchor, constant: -10),
        ])
        return wrap
    }

    private func actionCell(match: ActionMatch) -> NSView {
        let wrap = NSView()
        let badge = ResultBadge.from(source: match.source, kind: match.kind)
        let title = NSTextField(labelWithString: match.label)
        title.font = NSFont.systemFont(ofSize: 13, weight: .semibold)
        title.textColor = SpotlightTokens.text
        title.lineBreakMode = .byTruncatingTail
        title.translatesAutoresizingMaskIntoConstraints = false
        let subParts = [match.toolName, match.reason].compactMap { $0 }.filter { !$0.isEmpty }
        let sub = NSTextField(labelWithString: subParts.joined(separator: " · "))
        sub.font = NSFont.systemFont(ofSize: 11)
        sub.textColor = SpotlightTokens.muted
        sub.lineBreakMode = .byTruncatingTail
        sub.translatesAutoresizingMaskIntoConstraints = false
        let badgeLabel = NSTextField(labelWithString: badge.label)
        badgeLabel.font = NSFont.systemFont(ofSize: 10, weight: .medium)
        badgeLabel.textColor = SpotlightTokens.badgeColor(badge)
        badgeLabel.translatesAutoresizingMaskIntoConstraints = false
        wrap.addSubview(title)
        wrap.addSubview(sub)
        wrap.addSubview(badgeLabel)
        NSLayoutConstraint.activate([
            title.leadingAnchor.constraint(equalTo: wrap.leadingAnchor, constant: 12),
            title.trailingAnchor.constraint(equalTo: badgeLabel.leadingAnchor, constant: -8),
            title.topAnchor.constraint(equalTo: wrap.topAnchor, constant: 6),
            sub.leadingAnchor.constraint(equalTo: title.leadingAnchor),
            sub.trailingAnchor.constraint(equalTo: wrap.trailingAnchor, constant: -12),
            sub.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 2),
            badgeLabel.trailingAnchor.constraint(equalTo: wrap.trailingAnchor, constant: -12),
            badgeLabel.centerYAnchor.constraint(equalTo: title.centerYAnchor),
        ])
        return wrap
    }

    private func emptyCell(message: String, showCreate: Bool) -> NSView {
        let wrap = NSView()
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        let label = NSTextField(labelWithString: message.isEmpty ? "无匹配动作" : message)
        label.font = NSFont.systemFont(ofSize: 13)
        label.textColor = SpotlightTokens.muted
        label.alignment = .center
        stack.addArrangedSubview(label)
        if showCreate {
            let cta = NSTextField(labelWithString: "✦ 用 AI 创建")
            cta.font = NSFont.systemFont(ofSize: 13, weight: .medium)
            cta.textColor = SpotlightTokens.accent
            cta.alignment = .center
            stack.addArrangedSubview(cta)
        }
        wrap.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.centerXAnchor.constraint(equalTo: wrap.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: wrap.leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: wrap.trailingAnchor, constant: -12),
        ])
        return wrap
    }

    private func makeIconView(for tool: ToolView) -> NSView {
        let presentation = IconDisplay.presentation(
            iconUrl: tool.iconUrl,
            iconGlyph: tool.iconGlyph,
            fallbackIcon: tool.icon
        )
        switch presentation {
        case .glyph(let g):
            let label = NSTextField(labelWithString: g)
            label.font = NSFont.systemFont(ofSize: 16)
            label.isEditable = false
            label.isBordered = false
            label.drawsBackground = false
            return label
        case .url(let urlString):
            let imageView = NSImageView()
            imageView.imageScaling = .scaleProportionallyUpOrDown
            if urlString.hasPrefix("data:"), let img = decodeDataURL(urlString) {
                imageView.image = img
            } else if let url = URL(string: urlString) {
                DispatchQueue.global().async {
                    if let data = try? Data(contentsOf: url), let img = NSImage(data: data) {
                        DispatchQueue.main.async { imageView.image = img }
                    }
                }
            }
            return imageView
        case .placeholder:
            let box = NSView()
            box.wantsLayer = true
            box.layer?.cornerRadius = 4
            box.layer?.backgroundColor = SpotlightTokens.muted.withAlphaComponent(0.25).cgColor
            return box
        }
    }

    private func decodeDataURL(_ s: String) -> NSImage? {
        guard let comma = s.firstIndex(of: ",") else { return nil }
        let meta = s[s.startIndex..<comma]
        let b64 = String(s[s.index(after: comma)...])
        guard meta.contains("base64"), let data = Data(base64Encoded: b64) else { return nil }
        return NSImage(data: data)
    }

    private func statusColor(_ kind: String) -> NSColor {
        switch kind {
        case "running": return .systemGreen
        case "dormant": return .systemOrange
        case "stopped": return SpotlightTokens.muted
        default: return SpotlightTokens.muted.withAlphaComponent(0.5)
        }
    }
}

private final class SpotlightTableRowView: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        drawSelectedChrome()
    }

    override var isSelected: Bool {
        didSet { needsDisplay = true }
    }

    override func drawBackground(in dirtyRect: NSRect) {
        if isSelected {
            drawSelectedChrome()
        }
    }

    private func drawSelectedChrome() {
        let path = NSBezierPath(roundedRect: bounds.insetBy(dx: 2, dy: 1), xRadius: 10, yRadius: 10)
        SpotlightTokens.rowSelected.setFill()
        path.fill()
        SpotlightTokens.accentBorder.setStroke()
        path.lineWidth = 1
        path.stroke()
    }
}
