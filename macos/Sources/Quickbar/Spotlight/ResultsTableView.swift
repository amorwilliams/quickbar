import AppKit
import QuickbarKit

final class ResultsTableView: NSView, NSTableViewDataSource, NSTableViewDelegate {
    private let scroll = NSScrollView()
    private let table = NSTableView()
    private var rows: [ResultRow] = []
    var onActivate: ((ResultRow) -> Void)?
    var onSelectionChange: ((Int) -> Void)?

    struct ResultRow: Equatable {
        let toolId: String
        let actionId: String
        let modelId: String?
        let title: String
        let subtitle: String
        let requiresConfirm: Bool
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
        table.selectionHighlightStyle = .regular
        table.rowHeight = 48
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

    func setRows(_ rows: [ResultRow], selected: Int) {
        self.rows = rows
        table.reloadData()
        if !rows.isEmpty {
            let idx = min(max(0, selected), rows.count - 1)
            table.selectRowIndexes(IndexSet(integer: idx), byExtendingSelection: false)
            table.scrollRowToVisible(idx)
        }
    }

    func contentHeight() -> CGFloat {
        if rows.isEmpty { return 56 }
        return CGFloat(rows.count) * (table.rowHeight + table.intercellSpacing.height) + 8
    }

    func numberOfRows(in tableView: NSTableView) -> Int { rows.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("cell")
        let cell = (tableView.makeView(withIdentifier: id, owner: self) as? NSTableCellView) ?? {
            let c = NSTableCellView()
            c.identifier = id
            let title = NSTextField(labelWithString: "")
            title.font = NSFont.systemFont(ofSize: 14, weight: .semibold)
            title.lineBreakMode = .byTruncatingTail
            title.translatesAutoresizingMaskIntoConstraints = false
            let sub = NSTextField(labelWithString: "")
            sub.font = NSFont.systemFont(ofSize: 11)
            sub.textColor = .secondaryLabelColor
            sub.lineBreakMode = .byTruncatingTail
            sub.translatesAutoresizingMaskIntoConstraints = false
            c.addSubview(title)
            c.addSubview(sub)
            NSLayoutConstraint.activate([
                title.leadingAnchor.constraint(equalTo: c.leadingAnchor, constant: 12),
                title.trailingAnchor.constraint(equalTo: c.trailingAnchor, constant: -12),
                title.topAnchor.constraint(equalTo: c.topAnchor, constant: 6),
                sub.leadingAnchor.constraint(equalTo: title.leadingAnchor),
                sub.trailingAnchor.constraint(equalTo: title.trailingAnchor),
                sub.topAnchor.constraint(equalTo: title.bottomAnchor, constant: 2),
            ])
            c.textField = title
            c.objectValue = sub
            return c
        }()
        let rowData = rows[row]
        cell.textField?.stringValue = rowData.title
        (cell.objectValue as? NSTextField)?.stringValue = rowData.subtitle
        return cell
    }

    func tableViewSelectionDidChange(_ notification: Notification) {
        onSelectionChange?(table.selectedRow)
    }

    override func mouseDown(with event: NSEvent) {
        let loc = table.convert(event.locationInWindow, from: nil)
        let row = table.row(at: loc)
        if row >= 0, event.clickCount >= 2 {
            onActivate?(rows[row])
        } else {
            super.mouseDown(with: event)
        }
    }
}
