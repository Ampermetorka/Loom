import Foundation
import LoomCore
import LoomGeometry

enum TextEditorPaint: Equatable {
    case selection(CGRect, focused: Bool)
    case text(CGPoint)
    case flags(LoomTextCheckingSession.Mark, [LoomRect])
    case caret(CGRect)
}

extension LoomTextEditor {
    func basePaint(_ rects: [CGRect]) -> [TextEditorPaint] {
        var items = rects.map { TextEditorPaint.selection($0, focused: focused) }
        items.append(.text(CGPoint(x: textInset.width, y: textOriginY)))
        items.append(contentsOf: flagPaint())
        if let dropCaretIndex { items.append(.caret(caretRect(at: dropCaretIndex))) }
        return items
    }

    private var caretPlace: CGRect? { selection.length == 0 ? caretRect(at: selection.location) : nil }
    var showsCaret: Bool { focused && isInKeyWindow && isEditable && selection.length == 0 && view?.isHiddenOrHasHiddenAncestor != true }

    func caretPaint() -> [TextEditorPaint] { caretPaint(caretPlace) }

    private func caretPaint(_ place: CGRect?) -> [TextEditorPaint] {
        guard let place, showsCaret, caretVisible else { return [] }
        return [.caret(place)]
    }

    private func flagPaint() -> [TextEditorPaint] {
        guard lines.hasFlags, length > 0, var marks = lines.flagFrames(at: CGPoint(x: textInset.width, y: textOriginY)), let size = marks.double() else { return [] }
        return [LoomTextCheckingSession.Mark.spelling, .grammar].compactMap { mark in
            let dots = marks.items(minimum: 16) { reader in
                reader.point().map { LoomRect(x: $0.x, y: $0.y, width: size, height: size) }
            }
            guard let dots, !dots.isEmpty else { return nil }
            return .flags(mark, dots)
        }
    }

    func refresh() {
        needsFullRedraw = true
        refreshSelection()
    }

    func refreshSelection() {
        paintIsCurrent = false
        publishPaint()
    }

    func blinkCaret() {
        guard showsCaret else { return restartBlink() }
        caretVisible.toggle()
        publishPaint()
    }

    func publishPaint() {
        guard viewport != nil else { return }
        let rects = selectionRects()
        let base = paintIsCurrent ? nil : basePaint(rects)
        paintIsCurrent = true
        let place = caretPlace, caret = caretPaint(place)
        var area = place ?? CGRect.null
        for rect in rects { area = area.union(rect) }
        if let dropCaretIndex { area = area.union(caretRect(at: dropCaretIndex)) }
        invalidatedArea = needsFullRedraw ? nil : area.union(paintedArea).insetBy(dx: -2, dy: -2)
        needsFullRedraw = false
        paintedArea = area
        display(base, caret: caret, invalidating: invalidatedArea)
    }
}
