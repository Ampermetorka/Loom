import Foundation
@testable import LoomCore
@testable import LoomRenderer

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
        let secret = element.map(\.style.secretField).flatMap { $0.isEmpty ? nil : screen.painter.texts[.secret($0)] }
        return TypedText(text: secret ?? text, anchor: anchor, caret: caret, marked: from == UInt32.max ? nil : from..<to, undoDepth: undo)
    }

    func select(_ range: Range<Int>) { screen.edit(3, session: session, range: range, text: "", selected: nil) }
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
}
