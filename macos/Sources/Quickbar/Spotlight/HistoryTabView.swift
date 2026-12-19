import AppKit
import QuickbarKit

@MainActor
final class HistoryTabView: NSView, NSTableViewDataSource, NSTableViewDelegate, NSTextFieldDelegate {
    private let segmentTrack = NSView()
    private let operationsButton = NSButton(title: "操作历史", target: nil, action: nil)
    private let chatsButton = NSButton(title: "聊天记录", target: nil, action: nil)
    private let searchBox = CardView(cornerRadius: 10)
    private let searchIcon = NSImageView()
    private let searchField = NSTextField()
    private let clearButton = NSButton()
    private let refreshButton = NSButton()
    private let filterBar = HistoryFilterBarView()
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
    private var chatRows: [ChatHistoryRow] = []
    private var selectedIndex = 0
    private var suppressSelectionNotify = false
    private var lastQuery = ""
    private var segment: HistoryPaneSegment = .operations
    private var searchBoxHeight: NSLayoutConstraint?
    private var searchBoxTop: NSLayoutConstraint?
    private var filterTop: NSLayoutConstraint?
    private var filterHeight: NSLayoutConstraint?
    private var metaTopToFilter: NSLayoutConstraint?
    private var metaTopToSegment: NSLayoutConstraint?

    var onQueryChange: ((String) -> Void)?
    var onRefresh: (() -> Void)?
    var onActivate: (() -> Void)?
    var onSelectionChange: ((Int) -> Void)?
    var onEscape: (() -> Void)?
    var onSegmentChange: ((HistoryPaneSegment) -> Void)?
    var onStatusFilter: ((HistoryFilterLogic.Status) -> Void)?
    var onTimeFilter: ((HistoryFilterLogic.TimeRange) -> Void)?
    var onToolFilter: ((String?) -> Void)?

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
        loading: Bool,
        segment: HistoryPaneSegment = .operations,
        chatRows: [ChatHistoryRow] = [],
        chatEmptyCopy: String? = nil,
        filters: HistoryFilterLogic.State = HistoryFilterLogic.State(),
        toolChips: [HistoryFilterLogic.ToolChip] = [],
        fetchedCount: Int? = nil
    ) {
        let segmentChanged = self.segment != segment
        self.segment = segment
        lastQuery = query
        applySegmentChrome()
        filterBar.render(filters: filters, toolChips: toolChips)
        if segment == .operations, searchField.stringValue != query {
            searchField.stringValue = query
        }
        clearButton.isHidden = query.isEmpty || segment == .chats

        if segment == .chats {
            let rowsChanged = chatRows != self.chatRows || segmentChanged
            self.chatRows = chatRows
            self.items = []
            selectedIndex = selected
            if rowsChanged {
                suppressSelectionNotify = true
                table.reloadData()
                suppressSelectionNotify = false
                overlayScroller.refresh()
            }
            applySelection(count: chatRows.count, selected: selected, itemsChanged: rowsChanged)
            applyLoading(loading)
            applyChatMeta(query: query, count: chatRows.count, error: error, loading: loading)
            applyChatEmpty(query: query, count: chatRows.count, loading: loading, copy: chatEmptyCopy)
            return
        }

        let itemsChanged = items != self.items || segmentChanged
        self.items = items
        self.chatRows = []
        selectedIndex = selected
        if itemsChanged {
            suppressSelectionNotify = true
            table.reloadData()
            suppressSelectionNotify = false
            overlayScroller.refresh()
        }
        applySelection(count: items.count, selected: selected, itemsChanged: itemsChanged)
        applyLoading(loading)

        var meta: [String] = []
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if loading {
            meta.append("加载中…")
        } else if !items.isEmpty {
            if filters.isActive || !trimmed.isEmpty {
                meta.append(HistoryFilterLogic.countCopy(items.count))
            }
            if trimmed.isEmpty {
                if !filters.isActive {
                    meta.append("\(items.count) 条记录")
                }
                meta.append("选中后 ↵ 重跑")
            } else {
                if !filters.isActive {
                    meta.append("\(items.count) 个匹配")
                }
                meta.append("语义 · \(provider)")
                if degraded { meta.append("降级") }
            }
        } else if filters.isActive || !trimmed.isEmpty {
            meta.append(HistoryFilterLogic.countCopy(0))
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
            let searching = !trimmed.isEmpty || filters.isActive
            let fetched = fetchedCount ?? 0
            if let copy = HistoryFilterLogic.emptyCopy(
                fetchedCount: fetched,
                filteredCount: items.count,
                query: query,
                filters: filters
            ) {
                emptyTitle.stringValue = copy
            } else {
                emptyTitle.stringValue = searching ? HistoryFilterLogic.emptyMatchCopy : "暂无历史记录"
            }
            emptySubtitle.stringValue = searching ? "换个关键词或过滤条件试试" : "执行过的工具动作会出现在这里"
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
        applySegmentChrome()
        filterBar.refreshTheme()
        table.reloadData()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        refreshTheme()
    }

    private func setup() {
        segmentTrack.wantsLayer = true
        segmentTrack.layer?.cornerRadius = 8
        segmentTrack.translatesAutoresizingMaskIntoConstraints = false

        configureSegmentButton(operationsButton, tag: 0)
        configureSegmentButton(chatsButton, tag: 1)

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
            guard let self else { return }
            let count = self.segment == .chats ? self.chatRows.count : self.items.count
            guard row >= 0, row < count else { return }
            if self.segment == .chats {
                self.onSelectionChange?(row)
                self.onActivate?()
                return
            }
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

        addSubview(segmentTrack)
        segmentTrack.addSubview(operationsButton)
        segmentTrack.addSubview(chatsButton)
        addSubview(searchBox)
        searchBox.addSubview(searchIcon)
        searchBox.addSubview(searchField)
        searchBox.addSubview(clearButton)
        searchBox.addSubview(refreshButton)
        filterBar.translatesAutoresizingMaskIntoConstraints = false
        filterBar.onStatus = { [weak self] status in self?.onStatusFilter?(status) }
        filterBar.onTime = { [weak self] range in self?.onTimeFilter?(range) }
        filterBar.onTool = { [weak self] toolId in self?.onToolFilter?(toolId) }
        addSubview(filterBar)
        addSubview(metaLabel)
        addSubview(loadingIndicator)
        addSubview(scroll)
        addSubview(overlayScroller)
        addSubview(emptyView)

        let searchHeight = searchBox.heightAnchor.constraint(equalToConstant: 34)
        let searchTop = searchBox.topAnchor.constraint(equalTo: segmentTrack.bottomAnchor, constant: 6)
        let filtersTop = filterBar.topAnchor.constraint(equalTo: searchBox.bottomAnchor, constant: 6)
        let filtersHeight = filterBar.heightAnchor.constraint(equalToConstant: 52)
        let metaToFilter = metaLabel.topAnchor.constraint(equalTo: filterBar.bottomAnchor, constant: 6)
        let metaToSegment = metaLabel.topAnchor.constraint(equalTo: segmentTrack.bottomAnchor, constant: 6)
        searchBoxHeight = searchHeight
        searchBoxTop = searchTop
        filterTop = filtersTop
        filterHeight = filtersHeight
        metaTopToFilter = metaToFilter
        metaTopToSegment = metaToSegment

        NSLayoutConstraint.activate([
            segmentTrack.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            segmentTrack.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),
            segmentTrack.topAnchor.constraint(equalTo: topAnchor, constant: 6),
            segmentTrack.heightAnchor.constraint(equalToConstant: 28),

            operationsButton.leadingAnchor.constraint(equalTo: segmentTrack.leadingAnchor, constant: 2),
            operationsButton.topAnchor.constraint(equalTo: segmentTrack.topAnchor, constant: 2),
            operationsButton.bottomAnchor.constraint(equalTo: segmentTrack.bottomAnchor, constant: -2),
            operationsButton.trailingAnchor.constraint(equalTo: segmentTrack.centerXAnchor, constant: -2),

            chatsButton.leadingAnchor.constraint(equalTo: segmentTrack.centerXAnchor, constant: 2),
            chatsButton.topAnchor.constraint(equalTo: segmentTrack.topAnchor, constant: 2),
            chatsButton.bottomAnchor.constraint(equalTo: segmentTrack.bottomAnchor, constant: -2),
            chatsButton.trailingAnchor.constraint(equalTo: segmentTrack.trailingAnchor, constant: -2),

            searchBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            searchTop,
            searchHeight,
            searchBox.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),

            filterBar.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 10),
            filterBar.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -10),
            filtersTop,
            filtersHeight,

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

            metaLabel.leadingAnchor.constraint(equalTo: segmentTrack.leadingAnchor, constant: 4),
            metaToFilter,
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
        applySegmentChrome()
    }

    func focusSearch() {
        if segment == .operations {
            window?.makeFirstResponder(searchField)
        }
    }

    @objc private func refreshClicked() { onRefresh?() }

    @objc private func clearClicked() {
        searchField.stringValue = ""
        clearButton.isHidden = true
        onQueryChange?("")
        window?.makeFirstResponder(searchField)
    }

    @objc private func segmentClicked(_ sender: NSButton) {
        let next: HistoryPaneSegment = sender.tag == 1 ? .chats : .operations
        guard next != segment else { return }
        onSegmentChange?(next)
    }

    func controlTextDidChange(_ obj: Notification) {
        guard segment == .operations else { return }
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

    func numberOfRows(in tableView: NSTableView) -> Int {
        segment == .chats ? chatRows.count : items.count
    }

    func tableView(_ tableView: NSTableView, heightOfRow row: Int) -> CGFloat { 56 }

    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        SpotlightTableRowView()
    }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        if segment == .chats {
            return HistoryCellView(model: chatRowModel(chatRows[row]))
        }
        return HistoryCellView(model: rowModel(items[row]))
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
        var highlightQuery: String = ""
    }

    private func applySelection(count: Int, selected: Int, itemsChanged: Bool) {
        if count == 0 {
            suppressSelectionNotify = true
            table.deselectAll(nil)
            suppressSelectionNotify = false
        } else {
            let idx = min(max(0, selected), count - 1)
            if table.selectedRow != idx || table.selectedRowIndexes.count != 1 {
                suppressSelectionNotify = true
                table.selectRowIndexes(IndexSet(integer: idx), byExtendingSelection: false)
                suppressSelectionNotify = false
                table.scrollRowToVisible(idx)
            } else if itemsChanged {
                table.scrollRowToVisible(idx)
            }
        }
    }

    private func applyLoading(_ loading: Bool) {
        if loading {
            loadingIndicator.startAnimation(nil)
            loadingIndicator.isHidden = false
        } else {
            loadingIndicator.stopAnimation(nil)
            loadingIndicator.isHidden = true
        }
    }

    private func applyChatMeta(query: String, count: Int, error: String?, loading: Bool) {
        var meta: [String] = []
        let trimmed = query.trimmingCharacters(in: .whitespacesAndNewlines)
        if loading {
            meta.append("加载中…")
        } else if count > 0 {
            if trimmed.isEmpty {
                meta.append(ChatHistoryLogic.recentMetaCopy)
                meta.append("\(count) 条")
                meta.append("选中后 ↵ 打开")
            } else {
                meta.append("\(count) 个匹配")
            }
        }
        if let error, !error.isEmpty { meta.append(error) }
        metaLabel.stringValue = meta.joined(separator: " · ")
        metaLabel.textColor = error == nil ? SpotlightTokens.muted : SpotlightTokens.statusFailure
        metaLabel.isHidden = meta.isEmpty
    }

    private func applyChatEmpty(query: String, count: Int, loading: Bool, copy: String?) {
        let showEmpty = count == 0 && !loading
        emptyView.isHidden = !showEmpty
        scroll.isHidden = showEmpty
        overlayScroller.isHidden = showEmpty
        overlayScroller.needsDisplay = true
        if showEmpty {
            let searching = !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            emptyTitle.stringValue = copy ?? (searching ? ChatHistoryLogic.emptyMatchCopy : ChatHistoryLogic.emptyRecentCopy)
            emptySubtitle.stringValue = searching ? "换个关键词试试" : "开始对话后会出现在这里"
            emptyIcon.image = NSImage(
                systemSymbolName: searching ? "magnifyingglass" : "bubble.left.and.bubble.right",
                accessibilityDescription: nil
            )
        }
    }

    private func applySegmentChrome() {
        let chats = segment == .chats
        searchBox.isHidden = chats
        searchBoxHeight?.constant = chats ? 0 : 34
        searchBoxTop?.constant = chats ? 0 : 6
        filterBar.isHidden = chats
        filterHeight?.constant = chats ? 0 : 52
        filterTop?.constant = chats ? 0 : 6
        metaTopToFilter?.isActive = !chats
        metaTopToSegment?.isActive = chats
        refreshButton.isHidden = chats
        segmentTrack.layer?.backgroundColor = SpotlightTokens.cg(SpotlightTokens.tabTrack, in: self)
        styleSegmentButton(operationsButton, active: !chats)
        styleSegmentButton(chatsButton, active: chats)
    }

    private func configureSegmentButton(_ button: NSButton, tag: Int) {
        button.tag = tag
        button.isBordered = false
        button.bezelStyle = .inline
        button.wantsLayer = true
        button.layer?.cornerRadius = 6
        button.focusRingType = .none
        button.target = self
        button.action = #selector(segmentClicked(_:))
        button.translatesAutoresizingMaskIntoConstraints = false
    }

    private func styleSegmentButton(_ button: NSButton, active: Bool) {
        let title = NSAttributedString(
            string: button === operationsButton ? "操作历史" : "聊天记录",
            attributes: [
                .font: NSFont.systemFont(ofSize: 12, weight: .medium),
                .foregroundColor: active ? SpotlightTokens.text : SpotlightTokens.muted,
            ]
        )
        button.attributedTitle = title
        button.layer?.backgroundColor = SpotlightTokens.cg(active ? SpotlightTokens.tabSelected : NSColor.clear, in: self)
    }

    private func chatRowModel(_ row: ChatHistoryRow) -> RowModel {
        RowModel(
            symbol: "bubble.left.and.bubble.right",
            tileColor: SpotlightTokens.badgeColor(.aiCreate),
            title: row.title,
            subtitle: row.snippet,
            badge: "",
            badgeColor: SpotlightTokens.muted,
            time: row.timeLabel,
            highlightQuery: row.highlightQuery
        )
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

        let sub = NSTextField(labelWithString: "")
        sub.font = NSFont.systemFont(ofSize: 12, weight: .regular)
        sub.textColor = SpotlightTokens.muted
        sub.lineBreakMode = .byTruncatingTail
        sub.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        sub.translatesAutoresizingMaskIntoConstraints = false
        sub.attributedStringValue = Self.highlightedSubtitle(model.subtitle, query: model.highlightQuery)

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
        badge.isHidden = model.badge.isEmpty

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

    private static func highlightedSubtitle(_ text: String, query: String) -> NSAttributedString {
        let base: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 12, weight: .regular),
            .foregroundColor: SpotlightTokens.muted,
        ]
        let attr = NSMutableAttributedString(string: text, attributes: base)
        let ranges = ChatHistoryLogic.highlightRanges(in: text, query: query)
        let hi: [NSAttributedString.Key: Any] = [
            .font: NSFont.systemFont(ofSize: 12, weight: .semibold),
            .foregroundColor: SpotlightTokens.text,
            .backgroundColor: SpotlightTokens.badgeColor(.aiCreate).withAlphaComponent(0.28),
        ]
        for range in ranges {
            attr.addAttributes(hi, range: range)
        }
        return attr
    }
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

@MainActor
private final class HistoryFilterBarView: NSView {
    private let statusRow = NSStackView()
    private let toolRow = NSStackView()
    private var statusButtons: [NSButton] = []
    private var timeButtons: [NSButton] = []
    private var toolButtons: [NSButton] = []
    private var toolIds: [String?] = []

    var onStatus: ((HistoryFilterLogic.Status) -> Void)?
    var onTime: ((HistoryFilterLogic.TimeRange) -> Void)?
    var onTool: ((String?) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        statusRow.orientation = .horizontal
        statusRow.alignment = .centerY
        statusRow.spacing = 4
        statusRow.translatesAutoresizingMaskIntoConstraints = false
        toolRow.orientation = .horizontal
        toolRow.alignment = .centerY
        toolRow.spacing = 4
        toolRow.translatesAutoresizingMaskIntoConstraints = false
        addSubview(statusRow)
        addSubview(toolRow)
        NSLayoutConstraint.activate([
            statusRow.leadingAnchor.constraint(equalTo: leadingAnchor),
            statusRow.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            statusRow.topAnchor.constraint(equalTo: topAnchor),
            statusRow.heightAnchor.constraint(equalToConstant: 22),
            toolRow.leadingAnchor.constraint(equalTo: leadingAnchor),
            toolRow.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor),
            toolRow.topAnchor.constraint(equalTo: statusRow.bottomAnchor, constant: 4),
            toolRow.heightAnchor.constraint(equalToConstant: 22),
        ])
        for (idx, status) in HistoryFilterLogic.Status.allCases.enumerated() {
            let button = makeChip(title: status.title, tag: idx, action: #selector(statusClicked(_:)))
            statusButtons.append(button)
            statusRow.addArrangedSubview(button)
        }
        statusRow.addArrangedSubview(spacer())
        for (idx, range) in HistoryFilterLogic.TimeRange.allCases.enumerated() {
            let button = makeChip(title: range.title, tag: idx, action: #selector(timeClicked(_:)))
            timeButtons.append(button)
            statusRow.addArrangedSubview(button)
        }
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func render(filters: HistoryFilterLogic.State, toolChips: [HistoryFilterLogic.ToolChip]) {
        for (idx, status) in HistoryFilterLogic.Status.allCases.enumerated() {
            styleChip(statusButtons[idx], active: filters.status == status)
        }
        for (idx, range) in HistoryFilterLogic.TimeRange.allCases.enumerated() {
            styleChip(timeButtons[idx], active: filters.time == range)
        }
        rebuildToolChips(toolChips, selected: filters.toolId)
    }

    func refreshTheme() {
        render(
            filters: currentFiltersFromButtons(),
            toolChips: zip(toolIds, toolButtons).map { id, button in
                HistoryFilterLogic.ToolChip(toolId: id, title: button.title, count: 0)
            }
        )
    }

    private func currentFiltersFromButtons() -> HistoryFilterLogic.State {
        let statusIdx = statusButtons.firstIndex(where: { $0.layer?.borderWidth == 1 }) ?? 0
        let timeIdx = timeButtons.firstIndex(where: { $0.layer?.borderWidth == 1 }) ?? 0
        let toolIdx = toolButtons.firstIndex(where: { $0.layer?.borderWidth == 1 }) ?? 0
        let status = HistoryFilterLogic.Status.allCases[min(statusIdx, HistoryFilterLogic.Status.allCases.count - 1)]
        let time = HistoryFilterLogic.TimeRange.allCases[min(timeIdx, HistoryFilterLogic.TimeRange.allCases.count - 1)]
        let toolId = toolIds.indices.contains(toolIdx) ? toolIds[toolIdx] : nil
        return HistoryFilterLogic.State(status: status, time: time, toolId: toolId)
    }

    private func rebuildToolChips(_ chips: [HistoryFilterLogic.ToolChip], selected: String?) {
        let resolved = chips.isEmpty ? [HistoryFilterLogic.ToolChip(toolId: nil, title: "全部")] : chips
        if toolButtons.count != resolved.count {
            for view in toolRow.arrangedSubviews {
                toolRow.removeArrangedSubview(view)
                view.removeFromSuperview()
            }
            toolButtons.removeAll()
            toolIds.removeAll()
            for (idx, chip) in resolved.enumerated() {
                let button = makeChip(title: chip.title, tag: idx, action: #selector(toolClicked(_:)))
                toolButtons.append(button)
                toolIds.append(chip.toolId)
                toolRow.addArrangedSubview(button)
            }
        } else {
            for (idx, chip) in resolved.enumerated() {
                toolButtons[idx].title = chip.title
                toolButtons[idx].tag = idx
                toolIds[idx] = chip.toolId
            }
        }
        for (idx, chip) in resolved.enumerated() {
            styleChip(toolButtons[idx], active: chip.toolId == selected)
        }
    }

    private func makeChip(title: String, tag: Int, action: Selector) -> NSButton {
        let button = NSButton(title: title, target: self, action: action)
        button.tag = tag
        button.isBordered = false
        button.bezelStyle = .inline
        button.wantsLayer = true
        button.layer?.cornerRadius = 8
        button.focusRingType = .none
        button.font = NSFont.systemFont(ofSize: 11, weight: .medium)
        button.setContentHuggingPriority(.required, for: .horizontal)
        styleChip(button, active: false)
        return button
    }

    private func styleChip(_ button: NSButton, active: Bool) {
        button.layer?.backgroundColor = SpotlightTokens.cg(
            active ? SpotlightTokens.tabSelected : SpotlightTokens.tabTrack,
            in: self
        )
        button.layer?.borderWidth = active ? 1 : 0
        button.layer?.borderColor = SpotlightTokens.cg(SpotlightTokens.accent.withAlphaComponent(0.55), in: self)
        let title = NSAttributedString(
            string: button.title,
            attributes: [
                .font: NSFont.systemFont(ofSize: 11, weight: .medium),
                .foregroundColor: active ? SpotlightTokens.text : SpotlightTokens.muted,
            ]
        )
        button.attributedTitle = title
    }

    private func spacer() -> NSView {
        let view = NSView()
        view.translatesAutoresizingMaskIntoConstraints = false
        view.widthAnchor.constraint(equalToConstant: 8).isActive = true
        return view
    }

    @objc private func statusClicked(_ sender: NSButton) {
        let cases = HistoryFilterLogic.Status.allCases
        guard sender.tag >= 0, sender.tag < cases.count else { return }
        onStatus?(cases[sender.tag])
    }

    @objc private func timeClicked(_ sender: NSButton) {
        let cases = HistoryFilterLogic.TimeRange.allCases
        guard sender.tag >= 0, sender.tag < cases.count else { return }
        onTime?(cases[sender.tag])
    }

    @objc private func toolClicked(_ sender: NSButton) {
        guard sender.tag >= 0, sender.tag < toolIds.count else { return }
        onTool?(toolIds[sender.tag])
    }
}
