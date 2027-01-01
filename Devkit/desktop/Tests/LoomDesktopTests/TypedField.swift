import Foundation
@testable import LoomCore
@testable import LoomRenderer
import XCTest

struct TypedText: Equatable {
    var text = ""
    var anchor = 0
    var caret = 0
    var marked: Range<Int>?
    var undoDepth = 0

    var selection: Range<Int> { min(anchor, caret)..<max(anchor, caret) }
    var length: Int { text.utf16.count }
    var selected: String { (text as NSString).substring(with: NSRange(selection)) }

    subscript(range: Range<Int>) -> String { (text as NSString).substring(with: NSRange(range)) }
}

final class TypedField {
    fileprivate let screen: Screen
    private(set) weak var element: Element?
    let session: UInt32

    fileprivate init?(_ screen: Screen) {
        guard let shown = screen.typedField, let element = screen.rustFieldElement else { return nil }
        (self.screen, self.element, session) = (screen, element, shown.session)
    }

    var edit: TypedText {
        guard screen.rustFieldElement === element, var answer = screen.hostedPage?.observe([.string("editing")]), answer.integer(8) != nil, answer.count() != nil, answer.integer(8) != nil,
              let text = answer.text(), answer.count() != nil, let anchor = answer.count(), let caret = answer.count(), let from = answer.count(), let to = answer.count(), let undo = answer.count() else { return TypedText() }
        let secret = element.flatMap { e in Field.secret(e) ? FieldTexts.key(e) == nil ? e.style.binding.map { screen.runtime.slotValue(Int($0)).text } : screen.painter.texts.text(e) : nil }
        let hidden = element?.style.secure == true ? secret : nil, place = { (dots: Int) in hidden.map { String($0.prefix(dots)).utf16.count } ?? dots }
        return TypedText(text: secret ?? text, anchor: place(anchor), caret: place(caret), marked: from == UInt32.max ? nil : from..<to, undoDepth: undo)
    }

    var canRedo: Bool {
        guard let element, screen.readiesEdits(element, at: .zero, placing: false), let identity = screen.menuField, var answer = screen.hostedPage?.observe([.string("editing"), identity, .string("menu")]), answer.byte() != nil else { return false }
        return answer.byte() == 1
    }

    private func shown(_ range: Range<Int>) -> Range<Int> {
        guard element?.style.secure == true else { return range }
        let text = edit.text as NSString
        func dots(_ offset: Int) -> Int { text.substring(to: offset).count }
        return dots(range.lowerBound)..<dots(range.upperBound)
    }

    func caret(_ range: Range<Int>) throws -> CGRect { try XCTUnwrap(screen.caret(session, shown(range))) }
    func caret(_ offset: Int) throws -> CGRect { try caret(offset..<offset) }

    func select(_ range: Range<Int>) { screen.edit(3, session: session, range: shown(range), text: "", selected: nil) }

    func rows() throws -> [(start: Int, top: CGFloat)] {
        var offset = 0, rows = [(start: 0, top: try caret(0).minY)]
        for letter in edit.text {
            offset += letter.utf16.count
            let top = try caret(offset).minY
            if top > rows[rows.count - 1].top + 1 { rows.append((offset, top)) }
        }
        return rows
    }
}

extension TypedField {
    var spelled: (seen: Range<Int>, queries: Int, isLeft: Bool, isPending: Bool, waits: Bool, marks: [Range<Int>])? {
        guard let element, let page = screen.hostedPage, let id = page.handles([element]).first?.id, var answer = page.observe([.string("spelling"), .int(id)]),
              let start = answer.count(), let end = answer.count(), let queries = answer.count(), let left = answer.byte(), let pending = answer.byte(), let waits = answer.byte() else { return nil }
        var marks: [Range<Int>] = []
        while !answer.isAtEnd {
            guard let first = answer.count(), let last = answer.count() else { return nil }
            marks.append(first..<last)
        }
        return (start..<end, queries, left == 1, pending == 1, waits == 1, marks)
    }

    var marks: [Range<Int>] { spelled?.marks ?? [] }
}

extension Screen {
    var typing: TypedField? { TypedField(self) }

    func fieldFont(_ e: Element) -> (ascent: CGFloat, descent: CGFloat, line: LoomFieldLine) {
        let metrics = type.shaper.metrics(type.palette.face(e.effectiveFont)), ascent = CGFloat(metrics.ascent), descent = CGFloat(metrics.descent)
        return (ascent, descent, LoomFieldLine(ascent: ascent, descent: descent))
    }
}
