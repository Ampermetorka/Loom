import Foundation
import LoomCore

final class CodeDigits {
    private var link: ElementLink
    var entry = LoomCodeEntry()

    init(_ e: Element) { link = e.link }

    func follow(_ e: Element, text: String, caret: Int?) {
        if link !== e.link {
            link = e.link
            entry = LoomCodeEntry()
        }
        entry.resize(to: Field.limit(e))
        entry.show(text)
        entry.focused = caret.map(entry.cell)
    }
}

extension Painter {
    func digits(_ e: Element) -> CodeDigits {
        let digits = look(e).digits ?? CodeDigits(e), edit = field?.element === e ? field?.edit : nil
        digits.follow(e, text: edit?.text ?? texts.text(e), caret: edit?.selection.lowerBound)
        return digits
    }
}
