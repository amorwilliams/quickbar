import AppKit
import QuickbarKit

@MainActor
final class HistoryTabView: NSView, NSTableViewDataSource, NSTableViewDelegate, NSTextFieldDelegate {
    private let searchBox = CardView(cornerRadius: 10)
    private let searchIcon = NSImageView()
    private let searchField = NSTextField()
    private let clearButton = NSButton()
    private let refreshButton = NSButton()
    private let metaLabel = NSTextField(labelWithString: "")
    private let loadingIndicator = NSProgressIndicator()
    private let scroll = NSScrollView()
    private let overlayScroller = OverlayScrollerView()
    private let table = SpotlightTableView()
    private let emptyView = NSStackView()
    private let emptyIcon = NSImageView()
    private let emptyTitle = NSTextField(labelWithString: "")
    private let emptySubtitle = NSTextField(labelWithString: "")

    private var items: [HistoryListItem] = []
    private var selectedIndex = 0
    private var suppressSelectionNotify = false
    private var lastQuery = ""

    var onQueryChange: ((String) -> Void)?
    var onRefresh: (() -> Void)?
    var onActivate: (() -> Void)?
    var onSelectionChange: ((Int) -> Void)?
    var onEscape: (() -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        setup()
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(
        query: String,
        items: [HistoryListItem],
        selected: Int,
        provider: String,
        degraded: Bool,
        error: String?,
        loading: Bool
    ) {
        lastQuery = query
        if searchField.stringValue != query {
            searchField.stringValue = query
        }
        clearButton.isHidden = query.isEmpty

        let itemsChanged = items != self.items
        self.items = items
        selectedIndex = selected
        if itemsChanged {
            suppressSelectionNotify = true
            table.reloadData()
            suppressSelectionNotify = false
            overlayScroller.refresh()
        }
        if items.isEmpty {
            suppressSelectionNotify = true
            table.deselectAll(nil)
            suppressSelectionNotify = false
        } else {
            let idx = min(max(0, selected), items.count - 1)
            if table.selectedRow != idx || table.selectedRowIndexes.count != 1 {
                suppressSelectionNotify = true
                table.selectRowIndexes(IndexSet(integer: idx), byExtendingSelection: false)
                suppressSelectionNotify = false
                table.scrollRowToVisible(idx)
            } else if itemsChanged {
                table.scrollRowToVisible(idx)
            }
        }

        if loading {
            loadingIndicator.startAnimation(nil)
            loadingIndicator.isHidden = false
        } else {
            loadingIndicator.stopAnimation(nil)
            loadingIndicator.isHidden = true
        }

        var meta: [String] = []
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if loading {
            meta.append("加载中…")
        } else if !items.isEmpty {
            if trimmed.isEmpty {
                meta.append("\(items.count) 条记录")
                meta.append("选中后 ↵ 重跑")
            } else {
                meta.append("\(items.count) 个匹配")
                meta.append("语义 · \(provider)")
                if degraded { meta.append("降级") }
            }
        }
        if let error, !error.isEmpty { meta.append(error) }
        metaLabel.stringValue = meta.joined(separator: " · ")
        metaLabel.textColor = error == nil ? SpotlightTokens.muted : SpotlightTokens.statusFailure
        metaLabel.isHidden = meta.isEmpty

        let showEmpty = items.isEmpty && !loading
        emptyView.isHidden = !showEmpty
        scroll.isHidden = showEmpty
        overlayScroller.isHidden = showEmpty
        overlayScroller.needsDisplay = true
        if showEmpty {
            let searching = !trimmed.isEmpty
            emptyTitle.stringValue = searching ? "无匹配历史" : "暂无历史记录"
            emptySubtitle.stringValue = searching ? "换个关键词，或用语义描述试试" : "执行过的工具动作会出现在这里"
            emptyIcon.image = NSImage(
                systemSymbolName: searching ? "magnifyingglass" : "clock.arrow.circlepath",
                accessibilityDescription: nil
            )
        }
    }

    func refreshTheme() {
        searchField.textColor = SpotlightTokens.text
        searchIcon.contentTintColor = SpotlightTokens.muted
        refreshButton.contentTintColor = SpotlightTokens.muted
        clearButton.contentTintColor = SpotlightTokens.muted
        if let cell = searchField.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: searchField.placeholderString ?? "",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: searchField.font as Any,
                ]
            )
        }
        metaLabel.textColor = SpotlightTokens.muted
        emptyIcon.contentTintColor = SpotlightTokens.muted
        emptyTitle.textColor = SpotlightTokens.muted
        emptySubtitle.textColor = SpotlightTokens.muted
        overlayScroller.needsDisplay = true
        table.reloadData()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    private func setup() {
        searchBox.translatesAutoresizingMaskIntoConstraints = false

        searchIcon.image = (NSImage(systemSymbolName: "magnifyingglass", accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 13, weight: .regular))
        searchIcon.contentTintColor = SpotlightTokens.muted
        searchIcon.imageScaling = .scaleProportionallyDown
        searchIcon.translatesAutoresizingMaskIntoConstraints = false

        searchField.placeholderString = "搜索历史…"
        searchField.font = NSFont.systemFont(ofSize: 13, weight: .regular)
        searchField.isBordered = false
        searchField.isBezeled = false
        searchField.drawsBackground = false
        searchField.focusRingType = .none
        searchField.installCenteredCell()
        if let cell = searchField.cell as? NSTextFieldCell {
            cell.placeholderAttributedString = NSAttributedString(
                string: searchField.placeholderString ?? "",
                attributes: [
                    .foregroundColor: SpotlightTokens.placeholder,
                    .font: searchField.font as Any,
                ]
            )
        }
        searchField.delegate = self
        searchField.translatesAutoresizingMaskIntoConstraints = false

        clearButton.image = NSImage(systemSymbolName: "xmark.circle.fill", accessibilityDescription: "清除搜索")
        clearButton.isBordered = false
        clearButton.imagePosition = .imageOnly
        clearButton.contentTintColor = SpotlightTokens.muted
        clearButton.target = self
        clearButton.action = #selector(clearClicked)
        clearButton.toolTip = "清除搜索"
        clearButton.isHidden = true
        clearButton.translatesAutoresizingMaskIntoConstraints = false

        refreshButton.image = (NSImage(systemSymbolName: "arrow.clockwise", accessibilityDescription: "刷新"))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 12, weight: .medium))
        refreshButton.isBordered = false
        refreshButton.imagePosition = .imageOnly
        refreshButton.contentTintColor = SpotlightTokens.muted
        refreshButton.target = self
        refreshButton.action = #selector(refreshClicked)
        refreshButton.toolTip = "刷新 (⌘R)"
        refreshButton.translatesAutoresizingMaskIntoConstraints = false

        metaLabel.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        metaLabel.textColor = SpotlightTokens.muted
        metaLabel.lineBreakMode = .byTruncatingTail
        metaLabel.translatesAutoresizingMaskIntoConstraints = false

        loadingIndicator.style = .spinning
        loadingIndicator.controlSize = .small
        loadingIndicator.isDisplayedWhenStopped = false
        loadingIndicator.translatesAutoresizingMaskIntoConstraints = false

        scroll.drawsBackground = false
        scroll.hasVerticalScroller = false
        scroll.hasHorizontalScroller = false
        scroll.borderType = .noBorder
        scroll.translatesAutoresizingMaskIntoConstraints = false

        overlayScroller.translatesAutoresizingMaskIntoConstraints = false

        table.headerView = nil
        table.backgroundColor = .clear
        table.selectionHighlightStyle = .none
        table.rowHeight = 56
        table.intercellSpacing = NSSize(width: 0, height: 0)
        table.style = .plain
        table.gridStyleMask = []
        table.delegate = self
        table.dataSource = self
        let col = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("main"))
        col.width = 640
        table.addTableColumn(col)
        table.onRowClick = { [weak self] row, clicks in
            guard let self, row >= 0, row < self.items.count else { return }
            if clicks >= 2 {
                self.onSelectionChange?(row)
                self.onActivate?()
            }
        }
        scroll.documentView = table
        overlayScroller.attach(to: scroll)

        emptyIcon.contentTintColor = SpotlightTokens.muted
        emptyIcon.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 26, weight: .regular)
        emptyTitle.font = NSFont.systemFont(ofSize: 14, weight: .medium)
        emptyTitle.textColor = SpotlightTokens.muted
        emptySubtitle.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        emptySubtitle.textColor = SpotlightTokens.muted
        emptyView.orientation = .vertical
        emptyView.alignment = .centerX
        emptyView.spacing = 6
        emptyView.translatesAutoresizingMaskIntoConstraints = false
        emptyView.addArrangedSubview(emptyIcon)
        emptyView.addArrangedSubview(emptyTitle)
        emptyView.addArrangedSubview(emptySubtitle)
        emptyView.isHidden = true

        addSubview(searchBox)
        searchBox.addSubview(searchIcon)
        searchBox.addSubview(searchField)
        searchBox.addSubview(clearButton)
        searchBox.addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(loadingIndicator)
        addSubview(scroll)
        addSubview(overlayScroller)
        addSubview(emptyView)

        NSLayoutConstraint.activate([
            searchBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            searchBox.topAnchor.constraint(equalTo: topAnchor, constant: 6),
            searchBox.heightAnchor.constraint(equalToConstant: 34),
            searchBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),

            refreshButton.trailingAnchor.constraint(equalTo: searchBox.trailingAnchor, constant: -6),
            refreshButton.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),
            refreshButton.widthAnchor.constraint(equalToConstant: 24),
            refreshButton.heightAnchor.constraint(equalToConstant: 24),

            searchIcon.leadingAnchor.constraint(equalTo: searchBox.leadingAnchor, constant: 10),
            searchIcon.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),
            searchIcon.widthAnchor.constraint(equalToConstant: 15),
            searchIcon.heightAnchor.constraint(equalToConstant: 15),

            searchField.leadingAnchor.constraint(equalTo: searchIcon.trailingAnchor, constant: 6),
            searchField.trailingAnchor.constraint(equalTo: clearButton.leadingAnchor, constant: -4),
            searchField.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),

            clearButton.trailingAnchor.constraint(equalTo: refreshButton.leadingAnchor, constant: -2),
            clearButton.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),
            clearButton.widthAnchor.constraint(equalToConstant: 16),
            clearButton.heightAnchor.constraint(equalToConstant: 16),

            metaLabel.leadingAnchor.constraint(equalTo: searchBox.leadingAnchor, constant: 4),
            metaLabel.topAnchor.constraint(equalTo: searchBox.bottomAnchor, constant: 6),
            metaLabel.trailingAnchor.constraint(lessThanOrEqualTo: loadingIndicator.leadingAnchor, constant: -6),

            loadingIndicator.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -14),
            loadingIndicator.centerYAnchor.constraint(equalTo: metaLabel.centerYAnchor),

            scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 4),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -4),
            scroll.topAnchor.constraint(equalTo: metaLabel.bottomAnchor, constant: 8),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -4),

            overlayScroller.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            overlayScroller.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            overlayScroller.topAnchor.constraint(equalTo: scroll.topAnchor),
            overlayScroller.bottomAnchor.constraint(equalTo: scroll.bottomAnchor),

            emptyView.centerXAnchor.constraint(equalTo: scroll.centerXAnchor),
            emptyView.centerYAnchor.constraint(equalTo: scroll.centerYAnchor, constant: -6),
        ])
    }

    func focusSearch() {
        window?.makeFirstResponder(searchField)
    }

    @objc private func refreshClicked() { onRefresh?() }

    @objc private func clearClicked() {
        searchField.stringValue = ""
        clearButton.isHidden = true
        onQueryChange?("")
        window?.makeFirstResponder(searchField)
    }

    func controlTextDidChange(_ obj: Notification) {
        clearButton.isHidden = searchField.stringValue.isEmpty
        onQueryChange?(searchField.stringValue)
    }

    func control(_ control: NSControl, textView: NSTextView, doCommandBy commandSelector: Selector) -> Bool {
        if commandSelector == #selector(NSResponder.insertNewline(_:)) {
            onActivate?()
            return true
        }
        if commandSelector == #selector(NSResponder.moveDown(_:)) {
            onSelectionChange?(selectedIndex + 1)
            return true
        }
        if commandSelector == #selector(NSResponder.moveUp(_:)) {
            onSelectionChange?(selectedIndex - 1)
            return true
        }
        if commandSelector == #selector(NSResponder.cancelOperation(_:)) {
            onEscape?()
            return true
        }
        return false
    }

    // MARK: - Table

    func numberOfRows(in tableView: NSTableView) -> Int { items.count }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { 56 }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        SpotlightTableRowView()
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        HistoryCellView(model: rowModel(items[row]))
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !suppressSelectionNotify else { return }
        let row = table.selectedRow
        guard row >= 0 else { return }
        selectedIndex = row
        onSelectionChange?(row)
    }

    struct RowModel {
        var symbol: String
        var tileColor: NSColor
        var title: String
        var subtitle: String
        var badge: String
        var badgeColor: NSColor
        var time: String
    }

    private func rowModel(_ item: HistoryListItem) -> RowModel {
        switch item {
        case .audit(let r, let title):
            let failed = !r.ok
            var sub = r.message ?? r.error ?? r.outcome
            if sub.isEmpty { sub = r.outcome }
            if r.durationMs > 0 { sub += " · \(r.durationMs)ms" }
            return RowModel(
                symbol: failed ? "xmark" : "checkmark",
                tileColor: failed ? SpotlightTokens.statusFailure : SpotlightTokens.statusSuccess,
                title: title,
                subtitle: sub,
                badge: failed ? "失败" : "成功",
                badgeColor: failed ? SpotlightTokens.statusFailure : SpotlightTokens.statusSuccess,
                time: Self.relativeTime(r.tsStart)
            )
        case .hit(let h):
            let toolTitle = (h.toolName?.isEmpty == false ? h.toolName! : h.toolId)
            let actionTitle = (h.actionLabel?.isEmpty == false ? h.actionLabel! : h.actionId)
            var parts: [String] = []
            if let msg = h.message?.trimmingCharacters(in: .whitespacesAndNewlines), !msg.isEmpty {
                parts.append(msg)
            } else if let err = h.error?.trimmingCharacters(in: .whitespacesAndNewlines), !err.isEmpty {
                parts.append(err)
            }
            if h.durationMs > 0 { parts.append("\(h.durationMs)ms") }
            if h.occurrences > 1 { parts.append("×\(h.occurrences)") }
            let sub = parts.isEmpty ? h.outcome : parts.joined(separator: " · ")
            let isSemantic = h.matchKind == "semantic"
            return RowModel(
                symbol: isSemantic ? "sparkles" : "magnifyingglass",
                tileColor: isSemantic ? SpotlightTokens.badgeColor(.aiCreate) : SpotlightTokens.badgeColor(.localSemantic),
                title: "\(toolTitle) · \(actionTitle)",
                subtitle: sub,
                badge: isSemantic ? "语义" : (h.matchKind == "keyword" ? "关键词" : h.matchKind),
                badgeColor: isSemantic ? SpotlightTokens.badgeColor(.aiCreate) : SpotlightTokens.badgeColor(.localSemantic),
                time: Self.relativeTime(h.tsStart)
            )
        }
    }

    private static let timeFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "MM-dd HH:mm"
        return f
    }()

    private static let clockFormatter: DateFormatter = {
        let f = DateFormatter()
        f.locale = Locale(identifier: "zh_CN")
        f.dateFormat = "HH:mm"
        return f
    }()

    private static func relativeTime(_ ts: UInt64) -> String {
        guard ts > 0 else { return "" }
        let date = Date(timeIntervalSince1970: TimeInterval(ts))
        let cal = Calendar.current
        if cal.isDateInToday(date) { return "今天 \(clockFormatter.string(from: date))" }
        if cal.isDateInYesterday(date) { return "昨天 \(clockFormatter.string(from: date))" }
        return timeFormatter.string(from: date)
    }
}

// MARK: - Row view

private final class HistoryCellView: NSView {
    init(model: HistoryTabView.RowModel) {
        super.init(frame: .zero)
        let tile = HistoryIconTile(symbol: model.symbol, color: model.tileColor)
        tile.translatesAutoresizingMaskIntoConstraints = false

        let title = NSTextField(labelWithString: model.title)
        title.font = NSFont.systemFont(ofSize: 14, weight: .medium)
        title.textColor = SpotlightTokens.text
        title.lineBreakMode = .byTruncatingTail
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        title.translatesAutoresizingMaskIntoConstraints = false

        let sub = NSTextField(labelWithString: model.subtitle)
        sub.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        sub.textColor = SpotlightTokens.muted
        sub.lineBreakMode = .byTruncatingTail
        sub.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        sub.translatesAutoresizingMaskIntoConstraints = false

        let textStack = NSStackView(views: [title, sub])
        textStack.orientation = .vertical
        textStack.alignment = .leading
        textStack.spacing = 2
        textStack.translatesAutoresizingMaskIntoConstraints = false

        let badge = NSTextField(labelWithString: model.badge)
        badge.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        badge.textColor = model.badgeColor
        badge.alignment = .right
        badge.setContentHuggingPriority(.required, for: .horizontal)
        badge.setContentCompressionResistancePriority(.required, for: .horizontal)
        badge.translatesAutoresizingMaskIntoConstraints = false

        let time = NSTextField(labelWithString: model.time)
        time.font = NSFont.systemFont(ofSize: 11, weight: .regular)
        time.textColor = SpotlightTokens.muted
        time.alignment = .right
        time.translatesAutoresizingMaskIntoConstraints = false

        let trailing = NSStackView(views: [badge, time])
        trailing.orientation = .vertical
        trailing.alignment = .trailing
        trailing.spacing = 2
        trailing.translatesAutoresizingMaskIntoConstraints = false

        addSubview(tile)
        addSubview(textStack)
        addSubview(trailing)
        NSLayoutConstraint.activate([
            tile.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            tile.centerYAnchor.constraint(equalTo: centerYAnchor),
            tile.widthAnchor.constraint(equalToConstant: 28),
            tile.heightAnchor.constraint(equalToConstant: 28),
            textStack.leadingAnchor.constraint(equalTo: tile.trailingAnchor, constant: 12),
            textStack.centerYAnchor.constraint(equalTo: centerYAnchor),
            textStack.trailingAnchor.constraint(lessThanOrEqualTo: trailing.leadingAnchor, constant: -12),
            trailing.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -16),
            trailing.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }
}

private final class HistoryIconTile: NSView {
    init(symbol: String, color: NSColor) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 7
        layer?.backgroundColor = SpotlightTokens.cg(color.withAlphaComponent(0.22), in: self)
        let image = NSImageView()
        image.image = (NSImage(systemSymbolName: symbol, accessibilityDescription: nil))?
            .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 12, weight: .semibold))
        image.contentTintColor = color
        image.imageScaling = .scaleProportionallyDown
        image.translatesAutoresizingMaskIntoConstraints = false
        addSubview(image)
        NSLayoutConstraint.activate([
            image.centerXAnchor.constraint(equalTo: centerXAnchor),
            image.centerYAnchor.constraint(equalTo: centerYAnchor),
        ])
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }
}
