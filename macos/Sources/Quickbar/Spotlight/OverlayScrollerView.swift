import AppKit

/// Slim floating scroll indicator that never participates in layout, so the
/// list width stays identical whether or not the content overflows.
final class OverlayScrollerView: NSView {
    private weak var scrollView: NSScrollView?
    private var observer: NSObjectProtocol?
    private let thumbWidth: CGFloat = 5
    private let edgeInset: CGFloat = 3
    private let verticalInset: CGFloat = 4

    override init(frame frameRect: NSRect) {
        super.init(frame: frameRect)
        wantsLayer = true
        layer?.backgroundColor = NSColor.clear.cgColor
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    deinit {
        if let observer {
            NotificationCenter.default.removeObserver(observer)
        }
    }

    func attach(to scroll: NSScrollView) {
        scrollView = scroll
        scroll.contentView.postsBoundsChangedNotifications = true
        if let observer {
            NotificationCenter.default.removeObserver(observer)
        }
        observer = NotificationCenter.default.addObserver(
            forName: NSView.boundsDidChangeNotification,
            object: scroll.contentView,
            queue: .main
        ) { [weak self] _ in
            self?.refresh()
        }
        refresh()
    }

    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsDisplay = true
    }

    func refresh() {
        guard let scroll = scrollView, let doc = scroll.documentView else {
            isHidden = true
            return
        }
        let visible = scroll.contentView.bounds.height
        let total = doc.frame.height
        let overflows = total > visible + 0.5 && visible > 1
        isHidden = !overflows
        if overflows { needsDisplay = true }
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let scroll = scrollView, let doc = scroll.documentView else { return }
        let visible = scroll.contentView.bounds.height
        let total = doc.frame.height
        let maxScroll = total - visible
        guard maxScroll > 0.5 else { return }

        let trackHeight = bounds.height - verticalInset * 2
        guard trackHeight > 0 else { return }
        let thumbHeight = max(36, min(trackHeight, visible * visible / total))
        let offset = min(max(0, scroll.contentView.bounds.origin.y), maxScroll)
        let progress = offset / maxScroll
        let thumbTop = verticalInset + progress * (trackHeight - thumbHeight)

        // ResultsTableView is unflipped: convert top-based offset to bottom origin.
        let rect = NSRect(
            x: bounds.width - edgeInset - thumbWidth,
            y: bounds.height - thumbTop - thumbHeight,
            width: thumbWidth,
            height: thumbHeight
        )
        let path = NSBezierPath(roundedRect: rect, xRadius: thumbWidth / 2, yRadius: thumbWidth / 2)
        let isDark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let color = isDark
            ? NSColor.white.withAlphaComponent(0.32)
            : NSColor.black.withAlphaComponent(0.28)
        color.setFill()
        path.fill()
    }
}
