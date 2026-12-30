#if LOOM_PORTABLE
import Foundation

struct TypedCorrections {
    struct Place: Equatable {
        let location: Int
        let letters: [UInt16]

        func stands(in text: NSString, before caret: Int) -> Bool {
            let range = NSRange(location: location, length: letters.count)
            return NSMaxRange(range) <= min(caret, text.length) && Array(text.substring(with: range).utf16) == letters
        }
    }

    var waiting: Place?
    private var last: (location: Int, written: String)?
    private var kept: Set<String> = []

    mutating func mayChange(_ written: String, at location: Int) -> Bool {
        if let last, last.location == location, last.written == written { kept.insert(written) }
        return !kept.contains(written)
    }

    mutating func applied(_ written: String, at location: Int) { last = (location, written) }

    mutating func forgetPlaces() { (waiting, last) = (nil, nil) }
}

extension LoomTypesetEditor {
    private static let farthest = 600

    func startCorrection(after typed: String) {
        let caret = selection.location, text = characters
        guard isAutomaticSpellingCorrectionEnabled, Self.speller != nil, typed.last?.isWhitespace == true,
              let checked = LoomTextCheckingSession.typedRange(in: text, caret: caret) else { return }
        let start = max(checked.location, caret - Self.farthest), before = text.substring(with: NSRange(location: start, length: caret - start))
        guard before.dropLast().last?.isWhitespace == false else { return }
        corrections.waiting = TypedCorrections.Place(location: start, letters: Array(before.utf16))
        resumeCorrection()
    }

    func resumeCorrection() {
        guard let place = corrections.waiting else { return }
        guard mayCorrect(place), let speller = Self.speller else { return corrections.waiting = nil }
        let end = place.letters.count - 1
        guard let wrong = speller.check(place.letters, in: end ..< end).misspellings.last else { return }
        corrections.waiting = nil
        let range = NSRange(location: place.location + wrong.lowerBound, length: wrong.count), written = characters.substring(with: range)
        guard corrections.mayChange(written, at: range.location) else { return }
        speller.correction(after: place.letters) { [weak self] in
            if let self, let correction = $0, self.mayCorrect(place) { self.correct(range, from: written, to: correction) }
        }
    }

    private func mayCorrect(_ place: TypedCorrections.Place) -> Bool {
        isAutomaticSpellingCorrectionEnabled && isEditable && composition == nil && selection.length == 0 && place.stands(in: characters, before: selection.location)
    }

    private func correct(_ range: NSRange, from written: String, to correction: String) {
        let caret = selection.location, style = typingAttributes
        let correction = isAutomaticQuoteSubstitutionEnabled ? correction.replacingOccurrences(of: "'", with: "\u{2019}") : correction
        guard replace(range, keepingStyleIn: correction) else { return }
        corrections.applied(written, at: range.location)
        let applied = LoomTextCheckingSession.AppliedSubstitution(range: range, replacementLength: correction.utf16.count)
        setSelection(NSRange(location: LoomTextCheckingSession.adjustedCaret(from: caret, applied: [applied], finalTextLength: length), length: 0), user: false)
        typingAttributes = style
    }
}
#endif
