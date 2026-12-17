import AppKit
import QuickbarKit

@MainActor
final class HistoryTabView: NSView, NSTableViewDataSource, NSTableViewDelegate, NSTextFieldDelegate {
    private let searchBox = NSView()
    private let searchField = NSTextField()
    private let refreshButton = NSButton(title: "↻", target: nil, action: nil)
    private let metaLabel = NSTextField(labelWithString: "")
    private let scroll = NSScrollView()
    private let overlayScroller = OverlayScrollerView()
    private let table = NSTableView()
    private var items: [HistoryListItem] = []
    private var selectedIndex = 0
    private var suppressSelectionNotify = false

    var onQueryChange: ((String) -> Void)?
    var onRefresh: (() -> Void)?
    var onActivate: (() -> Void)?
    var onSelectionChange: ((Int) -> Void)?

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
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
        if searchField.stringValue != query {
            searchField.stringValue = query
        }
        self.items = items
        selectedIndex = selected
        table.reloadData()
        if !items.isEmpty {
            let idx = min(max(0, selected), items.count - 1)
            suppressSelectionNotify = true
            table.selectRowIndexes(IndexSet(integer: idx), byExtendingSelection: false)
            table.scrollRowToVisible(idx)
            suppressSelectionNotify = false
        }
        var meta: [String] = []
        if loading { meta.append("加载中…") }
        if !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            meta.append("provider: \(provider)")
            if degraded { meta.append("degraded") }
        }
        if let error, !error.isEmpty { meta.append(error) }
        if items.isEmpty, !loading {
            meta.append(query.isEmpty ? "暂无历史" : "无匹配历史")
        }
        metaLabel.stringValue = meta.joined(separator: " · ")
        metaLabel.textColor = error == nil ? .secondaryLabelColor : .systemRed
    }

    private func setup() {
        searchField.placeholderString = "搜索历史…"
        searchField.font = NSFont.systemFont(ofSize: 14)
        searchField.isBordered = false
        searchField.drawsBackground = false
        searchField.focusRingType = .none
        searchField.translatesAutoresizingMaskIntoConstraints = false
        searchBox.wantsLayer = true
        searchBox.layer?.cornerRadius = 8
        searchBox.layer?.borderWidth = 1
        searchBox.layer?.borderColor = NSColor.separatorColor.withAlphaComponent(0.35).cgColor
        searchBox.layer?.backgroundColor = NSColor.labelColor.withAlphaComponent(0.04).cgColor
        searchBox.translatesAutoresizingMaskIntoConstraints = false
        searchField.delegate = self
        searchField.translatesAutoresizingMaskIntoConstraints = false

        refreshButton.bezelStyle = .inline
        refreshButton.target = self
        refreshButton.action = #selector(refreshClicked)
        refreshButton.translatesAutoresizingMaskIntoConstraints = false
        refreshButton.toolTip = "刷新 (⌘R)"

        metaLabel.font = NSFont.systemFont(ofSize: 11)
        metaLabel.textColor = .secondaryLabelColor
        metaLabel.translatesAutoresizingMaskIntoConstraints = false

        scroll.drawsBackground = false
        scroll.hasVerticalScroller = false
        scroll.borderType = .noBorder
        overlayScroller.translatesAutoresizingMaskIntoConstraints = false
        scroll.translatesAutoresizingMaskIntoConstraints = false

        table.headerView = nil
        table.backgroundColor = .clear
        table.rowHeight = 44
        table.delegate = self
        table.dataSource = self
        table.addTableColumn(NSTableColumn(identifier: NSUserInterfaceItemIdentifier("main")))
        scroll.documentView = table

        addSubview(searchBox)
        searchBox.addSubview(searchField)
        addSubview(refreshButton)
        addSubview(metaLabel)
        addSubview(scroll)
        addSubview(overlayScroller)
        overlayScroller.attach(to: scroll)

        NSLayoutConstraint.activate([
            searchBox.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 14),
            searchBox.topAnchor.constraint(equalTo: topAnchor, constant: 8),
            searchBox.heightAnchor.constraint(equalToConstant: 28),
            searchBox.trailingAnchor.constraint(equalTo: refreshButton.leadingAnchor, constant: -8),

            searchField.leadingAnchor.constraint(equalTo: searchBox.leadingAnchor, constant: 8),
            searchField.trailingAnchor.constraint(equalTo: searchBox.trailingAnchor, constant: -8),
            searchField.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),

            refreshButton.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            refreshButton.centerYAnchor.constraint(equalTo: searchBox.centerYAnchor),

            metaLabel.leadingAnchor.constraint(equalTo: searchBox.leadingAnchor),
            metaLabel.topAnchor.constraint(equalTo: searchBox.bottomAnchor, constant: 4),
            metaLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),

            scroll.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 8),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -8),
            scroll.topAnchor.constraint(equalTo: metaLabel.bottomAnchor, constant: 6),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor, constant: -8),

            overlayScroller.leadingAnchor.constraint(equalTo: scroll.leadingAnchor),
            overlayScroller.trailingAnchor.constraint(equalTo: scroll.trailingAnchor),
            overlayScroller.topAnchor.constraint(equalTo: scroll.topAnchor),
            overlayScroller.bottomAnchor.constraint(equalTo: scroll.bottomAnchor),
        ])
    }

    func focusSearch() {
        window?.makeFirstResponder(searchField)
    }

    @objc private func refreshClicked() { onRefresh?() }

    func controlTextDidChange(_ obj: Notification) {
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
        return false
    }

    func numberOfRows(in tableView: NSTableView) -> Int { items.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let item = items[row]
        let selected = row == table.selectedRow
        let wrap = NSView()
        let title: String
        let sub: String
        let badge: String
        switch item {
        case .audit(let r):
            title = "\(r.toolId) · \(r.actionId)"
            sub = r.message ?? r.error ?? r.outcome
            badge = r.ok ? "ok" : "err"
        case .hit(let h):
            title = h.actionLabel ?? h.actionId
            let occ = h.occurrences > 1 ? " ×\(h.occurrences)" : ""
            sub = "\(h.toolName ?? h.toolId) · \(h.matchKind)\(occ)"
            badge = h.matchKind
        }
        let titleField = NSTextField(labelWithString: title + (selected ? "  ↵" : ""))
        titleField.font = NSFont.systemFont(ofSize: 13, weight: .medium)
        titleField.translatesAutoresizingMaskIntoConstraints = false
        let subField = NSTextField(labelWithString: sub)
        subField.font = NSFont.systemFont(ofSize: 11)
        subField.textColor = .secondaryLabelColor
        subField.translatesAutoresizingMaskIntoConstraints = false
        let badgeField = NSTextField(labelWithString: badge)
        badgeField.font = NSFont.systemFont(ofSize: 10)
        badgeField.textColor = .tertiaryLabelColor
        badgeField.translatesAutoresizingMaskIntoConstraints = false
        wrap.addSubview(titleField)
        wrap.addSubview(subField)
        wrap.addSubview(badgeField)
        NSLayoutConstraint.activate([
            titleField.leadingAnchor.constraint(equalTo: wrap.leadingAnchor, constant: 10),
            titleField.topAnchor.constraint(equalTo: wrap.topAnchor, constant: 4),
            titleField.trailingAnchor.constraint(equalTo: badgeField.leadingAnchor, constant: -8),
            subField.leadingAnchor.constraint(equalTo: titleField.leadingAnchor),
            subField.topAnchor.constraint(equalTo: titleField.bottomAnchor, constant: 2),
            subField.trailingAnchor.constraint(equalTo: wrap.trailingAnchor, constant: -10),
            badgeField.trailingAnchor.constraint(equalTo: wrap.trailingAnchor, constant: -10),
            badgeField.centerYAnchor.constraint(equalTo: titleField.centerYAnchor),
        ])
        return wrap
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        guard !suppressSelectionNotify else { return }
        onSelectionChange?(table.selectedRow)
    }

    override func mouseDown(with event: NSEvent) {
        let loc = table.convert(event.locationInWindow, from: nil)
        let row = table.row(at: loc)
        if row >= 0, event.clickCount >= 2 {
            onSelectionChange?(row)
            onActivate?()
        } else {
            super.mouseDown(with: event)
        }
    }
}
