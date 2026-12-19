import AppKit
import QuartzCore
import QuickbarKit

final class ResultsTableView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private let scroll = NSScrollView()
    private let overlayScroller = OverlayScrollerView()
    private let table = SpotlightTableView()
    private var rows: [DisplayRow] = []
    private var suppressSelectionNotify = false
    private var lastNotifiedIndex = -1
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

        var isSelectable: Bool { true }
    }

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.backgroundColor = NSColor.clear.cgColor

        scroll.drawsBackground = false
        scroll.hasVerticalScroller = false
        scroll.hasHorizontalScroller = false
        scroll.borderType = .noBorder

        table.headerView = nil
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.rowHeight = SpotlightHeight.rowHeight
        table.intercellSpacing = NSSize(width: 0, height: 0)
        table.style = .plain
        table.delegate = self
        table.dataSource = self
        table.gridStyleMask = []
        table.onRowClick = { [weak self] row, clicks in
            guard let self, row >= 0, row < self.rows.count else { return }
            let data = self.rows[row]
            switch data.kind {
            case .group(let name, _, _):
                // Select the group header before toggle so keyboard/mouse paths agree.
                self.selectSelectableRow(atTableRow: row)
                self.onToggleGroup?(name)
            case .tool(let tool, _):
                self.selectSelectableRow(atTableRow: row)
                self.onToggleTool?(tool.id)
            case .action:
                if clicks >= 2 { self.onActivate?(data) }
            case .empty(_, let showCreate):
                if showCreate, clicks >= 1 { self.onCreateEmpty?() }
            }
        }
        let col = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("main"))
        col.width = 640
        table.addTableColumn(col)
        scroll.documentView = table
        addSubview(scroll)
        addSubview(overlayScroller)
        overlayScroller.attach(to: scroll)
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func layout() {
        super.layout()
        scroll.frame = bounds
        overlayScroller.frame = bounds
        overlayScroller.refresh()
    }

    private func selectSelectableRow(atTableRow row: Int) {
        let selectable = rows.enumerated().filter { $0.element.isSelectable }.map(\.offset)
        guard let idx = selectable.firstIndex(of: row) else { return }
        if lastNotifiedIndex != idx {
            lastNotifiedIndex = idx
            onSelectionChange?(idx)
        }
        if table.selectedRow != row {
            suppressSelectionNotify = true
            table.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
            suppressSelectionNotify = false
        }
    }

    func reloadDataForTheme() {
        table.reloadData()
        overlayScroller.needsDisplay = true
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        reloadDataForTheme()
    }

    func setRows(_ rows: [DisplayRow], selectedSelectableIndex: Int) {
        let selectable = rows.enumerated().filter { $0.element.isSelectable }.map(\.offset)
        let targetRow: Int? = {
            guard !selectable.isEmpty else { return nil }
            // `< 0` means no selection (search results default).
            guard selectedSelectableIndex >= 0 else { return nil }
            let idx = min(selectedSelectableIndex, selectable.count - 1)
            return selectable[idx]
        }()

        let rowsChanged = rows != self.rows
        if rowsChanged {
            self.rows = rows
            suppressSelectionNotify = true
            table.reloadData()
            suppressSelectionNotify = false
            overlayScroller.refresh()
        }

        lastNotifiedIndex = selectedSelectableIndex

        guard let targetRow else {
            if table.selectedRow != -1 {
                suppressSelectionNotify = true
                table.deselectAll(nil)
                suppressSelectionNotify = false
            }
            return
        }

        // Only move the selection when it actually changes; this avoids
        // rebuilding row views / flashing the highlight on every arrow key.
        if table.selectedRow != targetRow || table.selectedRowIndexes.count != 1 {
            suppressSelectionNotify = true
            table.selectRowIndexes(IndexSet(integer: targetRow), byExtendingSelection: false)
            suppressSelectionNotify = false
            table.scrollRowToVisible(targetRow)
        } else if rowsChanged {
            table.scrollRowToVisible(targetRow)
        }
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat {
        switch rows[row].kind {
        case .group: return SpotlightHeight.groupHeaderHeight
        case .tool: return SpotlightHeight.toolHeaderHeight
        case .action: return SpotlightHeight.rowHeight
        case .empty: return SpotlightHeight.emptyHeight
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
        guard !suppressSelectionNotify else { return }
        let row = table.selectedRow
        guard row >= 0 else { return }
        let selectable = rows.enumerated().filter { $0.element.isSelectable }.map(\.offset)
        guard let idx = selectable.firstIndex(of: row) else { return }
        guard idx != lastNotifiedIndex else { return }
        lastNotifiedIndex = idx
        onSelectionChange?(idx)
    }

    // MARK: - Cells

    private func groupCell(name: String, collapsed: Bool, count: Int) -> NSView {
        _ = count
        let wrap = PassthroughView()
        let chevron = NSImageView()
        chevron.image = NSImage(
            systemSymbolName: collapsed ? "chevron.right" : "chevron.down",
            accessibilityDescription: collapsed ? "展开" : "折叠"
        )
        chevron.contentTintColor = SpotlightTokens.muted
        chevron.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 10, weight: .semibold)
        chevron.translatesAutoresizingMaskIntoConstraints = false

        let label = NSTextField(labelWithString: name)
        label.font = NSFont.systemFont(ofSize: 12, weight: .semibold)
        label.textColor = SpotlightTokens.muted
        label.translatesAutoresizingMaskIntoConstraints = false

        wrap.addSubview(chevron)
        wrap.addSubview(label)
        NSLayoutConstraint.activate([
            chevron.leadingAnchor.constraint(
                equalTo: wrap.leadingAnchor,
                constant: SpotlightLayout.listRowHorizontalPadding
            ),
            chevron.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            chevron.widthAnchor.constraint(equalToConstant: SpotlightLayout.listChevronColumnWidth),
            chevron.heightAnchor.constraint(equalToConstant: SpotlightLayout.listChevronColumnWidth),
            label.leadingAnchor.constraint(equalTo: chevron.trailingAnchor, constant: 6),
            label.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            label.trailingAnchor.constraint(
                lessThanOrEqualTo: wrap.trailingAnchor,
                constant: -SpotlightLayout.listTrailingPadding
            ),
        ])
        return wrap
    }

    private func toolCell(tool: ToolView, expanded: Bool) -> NSView {
        let wrap = PassthroughView()
        let chevron = NSImageView()
        chevron.image = NSImage(
            systemSymbolName: expanded ? "chevron.down" : "chevron.right",
            accessibilityDescription: expanded ? "折叠" : "展开"
        )
        chevron.contentTintColor = SpotlightTokens.muted
        chevron.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 10, weight: .semibold)
        chevron.translatesAutoresizingMaskIntoConstraints = false

        let icon = makeIconTile(
            presentation: IconDisplay.presentation(
                iconUrl: tool.iconUrl,
                iconGlyph: tool.iconGlyph,
                fallbackIcon: tool.icon
            ),
            fallbackSymbol: "wrench.and.screwdriver.fill",
            size: SpotlightLayout.listIconColumnWidth,
            initialTitle: tool.name,
            initialSeed: tool.id
        )
        icon.translatesAutoresizingMaskIntoConstraints = false

        let title = NSTextField(labelWithString: tool.name)
        title.font = NSFont.systemFont(ofSize: 14, weight: .medium)
        title.textColor = SpotlightTokens.text
        title.lineBreakMode = .byTruncatingTail
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.translatesAutoresizingMaskIntoConstraints = false

        let status = NSTextField(labelWithString: ActionSearch.shortStatus(of: tool))
        status.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        status.textColor = SpotlightTokens.muted
        status.translatesAutoresizingMaskIntoConstraints = false

        let dot = NSView()
        dot.wantsLayer = true
        dot.layer?.cornerRadius = 3.5
        dot.layer?.backgroundColor = statusColor(ActionSearch.statusKind(of: tool)).cgColor
        dot.translatesAutoresizingMaskIntoConstraints = false

        wrap.addSubview(chevron)
        wrap.addSubview(icon)
        wrap.addSubview(title)
        wrap.addSubview(dot)
        wrap.addSubview(status)
        NSLayoutConstraint.activate([
            chevron.leadingAnchor.constraint(
                equalTo: wrap.leadingAnchor,
                constant: SpotlightLayout.listRowHorizontalPadding
            ),
            chevron.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            chevron.widthAnchor.constraint(equalToConstant: SpotlightLayout.listChevronColumnWidth),
            chevron.heightAnchor.constraint(equalToConstant: SpotlightLayout.listChevronColumnWidth),
            icon.leadingAnchor.constraint(
                equalTo: chevron.trailingAnchor,
                constant: SpotlightLayout.listChevronSpacing
            ),
            icon.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: SpotlightLayout.listIconColumnWidth),
            icon.heightAnchor.constraint(equalToConstant: SpotlightLayout.listIconColumnWidth),
            title.leadingAnchor.constraint(
                equalTo: icon.trailingAnchor,
                constant: SpotlightLayout.listIconSpacing
            ),
            title.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            title.trailingAnchor.constraint(lessThanOrEqualTo: dot.leadingAnchor, constant: -8),
            status.trailingAnchor.constraint(
                equalTo: wrap.trailingAnchor,
                constant: -SpotlightLayout.listTrailingPadding
            ),
            status.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            dot.trailingAnchor.constraint(equalTo: status.leadingAnchor, constant: -6),
            dot.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            dot.widthAnchor.constraint(equalToConstant: 7),
            dot.heightAnchor.constraint(equalToConstant: 7),
        ])
        return wrap
    }

    private func actionCell(match: ActionMatch) -> NSView {
        let wrap = PassthroughView()
        let badge = ResultBadge.from(source: match.source, kind: match.kind)

        let icon = makeIconTile(
            presentation: IconDisplay.presentation(
                iconUrl: match.iconUrl,
                iconGlyph: match.iconGlyph,
                fallbackIcon: nil
            ),
            fallbackSymbol: (match.kind == .aiCreate || match.kind == .automationCreate)
                ? "sparkles" : "bolt.fill",
            size: SpotlightLayout.listIconColumnWidth,
            initialTitle: (match.kind == .aiCreate || match.kind == .automationCreate)
                ? nil : match.label,
            initialSeed: match.toolId.isEmpty ? match.label : match.toolId
        )
        icon.translatesAutoresizingMaskIntoConstraints = false

        let title = NSTextField(labelWithString: match.label)
        title.font = NSFont.systemFont(ofSize: 15, weight: .medium)
        title.textColor = SpotlightTokens.text
        title.lineBreakMode = .byTruncatingTail
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.translatesAutoresizingMaskIntoConstraints = false

        let subParts = [match.toolName, match.reason].compactMap { $0 }.filter { !$0.isEmpty }
        let sub = NSTextField(labelWithString: subParts.joined(separator: " · "))
        sub.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        sub.textColor = SpotlightTokens.muted
        sub.lineBreakMode = .byTruncatingTail
        sub.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        sub.translatesAutoresizingMaskIntoConstraints = false

        let badgeLabel = NSTextField(labelWithString: badge.label)
        badgeLabel.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        badgeLabel.textColor = SpotlightTokens.badgeColor(badge)
        badgeLabel.translatesAutoresizingMaskIntoConstraints = false
        badgeLabel.setContentHuggingPriority(.required, for: .horizontal)
        badgeLabel.setContentCompressionResistancePriority(.required, for: .horizontal)

        let textStack = NSStackView(views: [title, sub])
        textStack.orientation = .vertical
        textStack.alignment = .leading
        textStack.spacing = SpotlightLayout.listTextStackSpacing
        textStack.translatesAutoresizingMaskIntoConstraints = false

        wrap.addSubview(icon)
        wrap.addSubview(textStack)
        wrap.addSubview(badgeLabel)
        // Reserve the chevron gutter so action titles share the tool-row text edge.
        NSLayoutConstraint.activate([
            icon.leadingAnchor.constraint(
                equalTo: wrap.leadingAnchor,
                constant: SpotlightLayout.listIconLeadingInset(hasChevron: true)
            ),
            icon.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: SpotlightLayout.listIconColumnWidth),
            icon.heightAnchor.constraint(equalToConstant: SpotlightLayout.listIconColumnWidth),
            textStack.leadingAnchor.constraint(
                equalTo: icon.trailingAnchor,
                constant: SpotlightLayout.listIconSpacing
            ),
            textStack.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            textStack.trailingAnchor.constraint(lessThanOrEqualTo: badgeLabel.leadingAnchor, constant: -10),
            badgeLabel.trailingAnchor.constraint(
                equalTo: wrap.trailingAnchor,
                constant: -SpotlightLayout.listTrailingPadding
            ),
            badgeLabel.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
        ])
        return wrap
    }

    private func emptyCell(message: String, showCreate: Bool) -> NSView {
        let wrap = PassthroughView()
        let stack = NSStackView()
        stack.orientation = .vertical
        stack.alignment = .centerX
        stack.spacing = 10
        stack.translatesAutoresizingMaskIntoConstraints = false

        let symbol = NSImageView()
        symbol.image = NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil)
        symbol.contentTintColor = SpotlightTokens.muted.withAlphaComponent(0.65)
        symbol.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 24, weight: .regular)
        symbol.translatesAutoresizingMaskIntoConstraints = false

        let label = NSTextField(labelWithString: message.isEmpty ? "无匹配动作" : message)
        label.font = NSFont.systemFont(ofSize: 14, weight: .regular)
        label.textColor = SpotlightTokens.muted
        label.alignment = .center

        stack.addArrangedSubview(symbol)
        stack.addArrangedSubview(label)

        if showCreate {
            let cta = EmptyCreateButton()
            cta.onClick = { [weak self] in self?.onCreateEmpty?() }
            stack.addArrangedSubview(cta)
        }

        wrap.addSubview(stack)
        NSLayoutConstraint.activate([
            symbol.widthAnchor.constraint(equalToConstant: 30),
            symbol.heightAnchor.constraint(equalToConstant: 30),
            stack.centerXAnchor.constraint(equalTo: wrap.centerXAnchor),
            stack.centerYAnchor.constraint(equalTo: wrap.centerYAnchor),
            stack.leadingAnchor.constraint(greaterThanOrEqualTo: wrap.leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(lessThanOrEqualTo: wrap.trailingAnchor, constant: -12),
        ])
        return wrap
    }

    // MARK: - Icons

    private static let initialPalette: [NSColor] = [
        NSColor(srgbRed: 0.25, green: 0.50, blue: 0.92, alpha: 1),
        NSColor(srgbRed: 0.45, green: 0.38, blue: 0.88, alpha: 1),
        NSColor(srgbRed: 0.66, green: 0.38, blue: 0.86, alpha: 1),
        NSColor(srgbRed: 0.88, green: 0.35, blue: 0.56, alpha: 1),
        NSColor(srgbRed: 0.92, green: 0.51, blue: 0.22, alpha: 1),
        NSColor(srgbRed: 0.16, green: 0.66, blue: 0.68, alpha: 1),
        NSColor(srgbRed: 0.22, green: 0.68, blue: 0.44, alpha: 1),
        NSColor(srgbRed: 0.86, green: 0.32, blue: 0.30, alpha: 1),
    ]

    private static func fnv1a(_ s: String) -> UInt32 {
        var hash: UInt32 = 2166136261
        for byte in s.utf8 {
            hash ^= UInt32(byte)
            hash = hash &* 16777619
        }
        return hash
    }

    private func addInitialTile(
        to tile: NSView,
        title: String?,
        seed: String?,
        size: CGFloat
    ) -> Bool {
        let trimmed = (title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = trimmed.first else { return false }
        let key = (seed?.isEmpty == false ? seed! : trimmed)
        let color = Self.initialPalette[Int(Self.fnv1a(key) % UInt32(Self.initialPalette.count))]
        tile.layer?.backgroundColor = color.cgColor

        let label = NSTextField(labelWithString: String(first))
        label.font = NSFont.systemFont(ofSize: size * 0.48, weight: .semibold)
        label.textColor = .white
        label.alignment = .center
        label.lineBreakMode = .byClipping
        label.isEditable = false
        label.isBordered = false
        label.drawsBackground = false
        label.translatesAutoresizingMaskIntoConstraints = false
        tile.addSubview(label)
        NSLayoutConstraint.activate([
            label.centerXAnchor.constraint(equalTo: tile.centerXAnchor),
            label.centerYAnchor.constraint(equalTo: tile.centerYAnchor),
        ])
        return true
    }

    private func makeIconTile(
        presentation: IconPresentation,
        fallbackSymbol: String,
        size: CGFloat,
        initialTitle: String? = nil,
        initialSeed: String? = nil
    ) -> NSView {
        let tile = NSView()
        tile.wantsLayer = true
        tile.layer?.cornerRadius = size >= 32 ? 8 : 7
        tile.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.iconTileFill, in: tile)
        tile.layer?.masksToBounds = true

        switch presentation {
        case .glyph(let g):
            let label = NSTextField(labelWithString: g)
            label.font = NSFont.systemFont(ofSize: size * 0.55)
            label.alignment = .center
            label.isEditable = false
            label.isBordered = false
            label.drawsBackground = false
            label.translatesAutoresizingMaskIntoConstraints = false
            tile.addSubview(label)
            NSLayoutConstraint.activate([
                label.centerXAnchor.constraint(equalTo: tile.centerXAnchor),
                label.centerYAnchor.constraint(equalTo: tile.centerYAnchor),
            ])
        case .url(let urlString):
            let imageView = NSImageView()
            imageView.imageScaling = .scaleProportionallyUpOrDown
            imageView.wantsLayer = true
            imageView.layer?.cornerRadius = 6
            imageView.layer?.masksToBounds = true
            imageView.translatesAutoresizingMaskIntoConstraints = false
            tile.addSubview(imageView)
            NSLayoutConstraint.activate([
                imageView.leadingAnchor.constraint(equalTo: tile.leadingAnchor, constant: 2),
                imageView.trailingAnchor.constraint(equalTo: tile.trailingAnchor, constant: -2),
                imageView.topAnchor.constraint(equalTo: tile.topAnchor, constant: 2),
                imageView.bottomAnchor.constraint(equalTo: tile.bottomAnchor, constant: -2),
            ])
            if urlString.hasPrefix("data:"), let img = decodeDataURL(urlString) {
                imageView.image = img
            } else if let url = URL(string: urlString) {
                DispatchQueue.global().async {
                    if let data = try? Data(contentsOf: url), let img = NSImage(data: data) {
                        DispatchQueue.main.async { imageView.image = img }
                    }
                }
            }
        case .placeholder:
            if addInitialTile(to: tile, title: initialTitle, seed: initialSeed, size: size) {
                break
            }
            let imageView = NSImageView()
            imageView.image = NSImage(systemSymbolName: fallbackSymbol, accessibilityDescription: nil)
            imageView.contentTintColor = .white
            imageView.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: size * 0.45, weight: .semibold)
            imageView.translatesAutoresizingMaskIntoConstraints = false
            tile.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.78), in: tile)
            tile.addSubview(imageView)
            NSLayoutConstraint.activate([
                imageView.centerXAnchor.constraint(equalTo: tile.centerXAnchor),
                imageView.centerYAnchor.constraint(equalTo: tile.centerYAnchor),
            ])
        }
        return tile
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
        case "running": return SpotlightTokens.statusSuccess
        case "dormant": return SpotlightTokens.statusWarning
        case "stopped": return SpotlightTokens.muted
        default: return SpotlightTokens.muted.withAlphaComponent(0.5)
        }
    }
}

// MARK: - Row chrome (selection / hover, no stroke)

final class SpotlightTableRowView: NSTableRowView {
    private var hover = false
    private var tracking: NSTrackingArea?

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let tracking { removeTrackingArea(tracking) }
        let area = NSTrackingArea(
            rect: bounds,
            options: [.activeInKeyWindow, .mouseEnteredAndExited, .inVisibleRect],
            owner: self,
            userInfo: nil
        )
        tracking = area
        addTrackingArea(area)
    }

    override func mouseEntered(with event: NSEvent) {
        hover = true
        needsDisplay = true
    }

    override func mouseExited(with event: NSEvent) {
        hover = false
        needsDisplay = true
    }

    override func drawSelection(in dirtyRect: NSRect) {
        drawSelectedChrome()
    }

    override var isSelected: Bool {
        didSet { needsDisplay = true }
    }

    override func drawBackground(in dirtyRect: NSRect) {
        if isSelected {
            drawSelectedChrome()
        } else if hover {
            drawHoverChrome()
        }
    }

    private func selectionRect() -> NSRect {
        bounds.insetBy(dx: 6, dy: 1)
    }

    private func drawSelectedChrome() {
        let path = NSBezierPath(roundedRect: selectionRect(), xRadius: 12, yRadius: 12)
        SpotlightTokens.rowSelected.setFill()
        path.fill()
    }

    private func drawHoverChrome() {
        let path = NSBezierPath(roundedRect: selectionRect(), xRadius: 12, yRadius: 12)
        SpotlightTokens.rowHover.setFill()
        path.fill()
    }
}

// MARK: - Empty-state CTA

private final class EmptyCreateButton: NSView {
    var onClick: (() -> Void)?
    private let icon = NSImageView()
    private let label = NSTextField(labelWithString: "用 AI 创建")

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.cornerRadius = 10
        layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.16), in: self)

        icon.image = NSImage(systemSymbolName: "sparkles", accessibilityDescription: nil)
        icon.contentTintColor = SpotlightTokens.accent
        icon.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 12, weight: .semibold)
        icon.translatesAutoresizingMaskIntoConstraints = false

        label.font = NSFont.systemFont(ofSize: 13, weight: .medium)
        label.textColor = SpotlightTokens.accent
        label.translatesAutoresizingMaskIntoConstraints = false

        addSubview(icon)
        addSubview(label)
        NSLayoutConstraint.activate([
            heightAnchor.constraint(equalToConstant: 34),
            icon.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            icon.centerYAnchor.constraint(equalTo: centerYAnchor),
            icon.widthAnchor.constraint(equalToConstant: 14),
            icon.heightAnchor.constraint(equalToConstant: 14),
            label.leadingAnchor.constraint(equalTo: icon.trailingAnchor, constant: 6),
            label.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -14),
            label.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func mouseDown(with event: NSEvent) {
        onClick?()
    }
}


/// Table view that reports row clicks before AppKit's selection handling so
/// non-selectable group / tool rows can toggle and action rows can activate.
final class SpotlightTableView: NSTableView {
    var onRowClick: ((Int, Int) -> Void)?

    override func mouseDown(with event: NSEvent) {
        let loc = convert(event.locationInWindow, from: nil)
        let row = self.row(at: loc)
        if row >= 0 {
            onRowClick?(row, event.clickCount)
        }
        super.mouseDown(with: event)
    }
}

/// Cell container that never swallows mouse events; clicks reach the table.
final class PassthroughView: NSView {
    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}
