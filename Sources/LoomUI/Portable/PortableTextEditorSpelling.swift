#if LOOM_PORTABLE
import CLoomBridge
import Foundation
import LoomBridge
import LoomSpelling

extension LoomTypesetEditor {
    public static func checkSpellingAgain() { editors.live.forEach { $0.checkSpellingAgain() } }

    public func misspelling(at point: CGPoint, done: @escaping (LoomMisspelling?) -> Void) {
        guard let speller = Self.speller, let range = misspelledRange(at: index(at: point)) else { return done(nil) }
        let word = characters.substring(with: range)
        speller.suggestions(for: word, limit: TextEditorMenuPolicy.maxSpellingGuesses) { done(LoomMisspelling(range: range, word: word, guesses: $0)) }
    }

    public func correct(_ misspelling: LoomMisspelling, with guess: String) {
        unmark()
        apply(TextEditorSpellingChoice(range: misspelling.range, word: misspelling.word, replacement: guess))
    }

    func misspellings(in range: NSRange, typingAt caret: Int?) -> [NSRange] {
        guard let speller = Self.speller else { return [] }
        let letters = Array(characters.substring(with: range).utf16)
        let found = speller.check(letters, in: 0 ..< letters.count, typingAt: caret.map { $0 - range.location })
        let wrong = found.misspellings + (found.typed.map { [$0] } ?? [])
        return wrong.map { NSRange(location: range.location + $0.lowerBound, length: $0.count) }
    }

    private func checkSpellingAgain() {
        let all = NSRange(location: 0, length: length)
        guard composition == nil else { return textChecking.recordEdit(range: all, delta: 0, textLength: length) }
        checkText(in: all, skippingCaretWord: textChecking.skippedRange != nil)
        refreshSelection()
        correctWord(typed: false)
    }

    private var canCorrect: Bool { isAutomaticSpellingCorrectionEnabled && isEditable && composition == nil && selection.length == 0 }

    func correctWord(typed: Bool) {
        guard canCorrect, let speller = Self.speller else { return }
        lines.settle()
        let place = loom_editor_completed_word(lines.session, selection.location, typed)
        guard place.length > 0, let token = try? LoomBridgeObject(place.token) else { return }
        let end = place.length - 1
        guard let wrong = speller.check([], in: end ..< end, place: token).misspellings.last, canCorrect else { return }
        let range = NSRange(location: place.start + wrong.lowerBound, length: wrong.count)
        lines.settle()
        guard token.use({ loom_editor_correction(lines.session, $0, selection.location, range.location, range.length) }) else { return }
        speller.correction(at: token) { [weak self] guess in
            guard let self, let guess, self.canCorrect else { return }
            self.lines.settle()
            let caret = self.selection.location, style = self.typingAttributes
            guard token.use({ loom_editor_correction(self.lines.session, $0, caret, range.location, range.length) }) else { return }
            let correction = self.isAutomaticQuoteSubstitutionEnabled ? guess.replacingOccurrences(of: "'", with: "\u{2019}") : guess
            guard self.replace(range, keepingStyleIn: correction) else { return }
            let next = token.use { loom_typing_caret(caret, [range.location, range.length, correction.utf16.count], 1, self.length, self.lines.session, $0) }
            self.setSelection(NSRange(location: next, length: 0), user: false)
            self.typingAttributes = style
        }
    }
}
#endif
