import AppKit

/// Vertically centers single-line text and placeholder inside an `NSTextField`.
final class CenteredTextFieldCell: NSTextFieldCell {
    override func drawingRect(forBounds rect: NSRect) -> NSRect {
        let ideal = super.drawingRect(forBounds: rect)
        let delta = rect.height - ideal.height
        guard delta > 0 else { return ideal }
        var centered = ideal
        centered.origin.y = rect.minY + floor(delta / 2)
        return centered
    }

    override func edit(
        withFrame rect: NSRect,
        in controlView: NSView,
        editor textObj: NSText,
        delegate: Any?,
        event: NSEvent?
    ) {
        super.edit(
            withFrame: drawingRect(forBounds: rect),
            in: controlView,
            editor: textObj,
            delegate: delegate,
            event: event
        )
    }

    override func select(
        withFrame rect: NSRect,
        in controlView: NSView,
        editor textObj: NSText,
        delegate: Any?,
        start selStart: Int,
        length selLength: Int
    ) {
        super.select(
            withFrame: drawingRect(forBounds: rect),
            in: controlView,
            editor: textObj,
            delegate: delegate,
            start: selStart,
            length: selLength
        )
    }
}

extension NSTextField {
    /// Install a vertically centered cell while preserving current string/placeholder.
    func installCenteredCell() {
        let prior = stringValue
        let placeholder = placeholderString
        let font = self.font
        let color = textColor
        let editable = isEditable
        let selectable = isSelectable
        let bordered = isBordered
        let bezeled = isBezeled
        let draws = drawsBackground
        let bg = backgroundColor
        let ring = focusRingType
        let align = alignment

        let cell = CenteredTextFieldCell(textCell: prior)
        cell.isEditable = editable
        cell.isSelectable = selectable
        cell.isBordered = bordered
        cell.isBezeled = bezeled
        cell.drawsBackground = draws
        cell.backgroundColor = bg
        cell.focusRingType = ring
        cell.font = font
        cell.textColor = color
        cell.alignment = align
        cell.placeholderString = placeholder
        cell.usesSingleLineMode = true
        cell.lineBreakMode = .byTruncatingTail
        self.cell = cell
    }
}
