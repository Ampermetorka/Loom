import Foundation

extension TextEditorSpellingChoice {
    func applies(to text: NSString) -> Bool {
        range.location >= 0 && NSMaxRange(range) <= text.length && text.substring(with: range) == word
    }
}

extension LoomTextCheckingSession {
    static func typedRange(in text: NSString, caret: Int) -> NSRange? {
        let paragraph = text.paragraphRange(for: NSRange(location: max(0, caret - 1), length: 0))
        return caret > paragraph.location ? NSRange(location: paragraph.location, length: caret - paragraph.location) : nil
    }
}
