#if LOOM_PORTABLE
import CLoomHost
import Foundation
import LoomCore
import LoomSpelling
import LoomUI

struct FieldSpelling {
    static let mostLetters = 4_096
    static let longestTurn: UInt64 = 4_000_000

    var sent: UInt64?
    private(set) var marks: [Range<Int>] = [] { didSet { if marks != oldValue { sent = nil } } }
    private(set) var text = ""
    private var letters: [UInt16] = []
    private var session = LoomTextCheckingSession()
    private var pending = IndexSet()
    private var selection = 0..<0
    private var revision: Int?
    private var isComposing = false

    var isPending: Bool { !pending.isEmpty }

    func waits(in seen: Range<Int>) -> Bool { pending.intersects(integersIn: seen) }

    func needsUpdate(_ checker: LoomSpellingChecker, seen: Range<Int>) -> Bool { revision != checker.revision || waits(in: seen) }

    struct Typed {
        var text: String
        var selection: Range<Int>
        var isMarked = false
        var isTyping = false
    }

    mutating func update(_ edit: Typed, _ checker: LoomSpellingChecker, seen: Range<Int> = 0..<Int.max, isLeft: Bool = false) {
        follow(edit.text)
        guard !edit.isMarked else { isComposing = true; return }
        let types = (edit.isTyping || isComposing) && !isLeft && edit.selection.isEmpty
        isComposing = false
        if revision != checker.revision {
            revision = checker.revision
            session.skippedRange = nil
            pending = IndexSet(integersIn: letters.indices)
        } else if isLeft || selection != edit.selection {
            let caret = NSRange(isLeft ? letters.count + 1..<letters.count + 1 : edit.selection)
            if let skipped = session.takeRecheckSkippedRange(selection: caret).flatMap({ Range($0) }) { add(skipped) }
        }
        selection = edit.selection
        check(seen, typingAt: types ? edit.selection.lowerBound : nil, checker)
    }

    private mutating func add(_ range: Range<Int>) {
        pending.insert(integersIn: range.isEmpty ? max(0, range.lowerBound - 1)..<min(letters.count, range.upperBound + 1) : range)
    }

    private mutating func follow(_ new: String) {
        guard text != new || text.utf16.count != new.utf16.count else { return }
        let old = letters
        (text, letters, sent) = (new, Array(new.utf16), marks.isEmpty ? sent : nil)
        var start = 0, end = 0
        let shared = min(old.count, letters.count)
        while start < shared, old[start] == letters[start] { start += 1 }
        while end < shared - start, old[old.count - 1 - end] == letters[letters.count - 1 - end] { end += 1 }
        let last = old.count - end, delta = letters.count - old.count
        func untouched(_ range: Range<Int>) -> Range<Int>? {
            range.upperBound < start ? range : range.lowerBound > last ? range.lowerBound + delta..<range.upperBound + delta : nil
        }
        marks = marks.compactMap(untouched)
        pending.remove(integersIn: start..<last)
        if delta != 0 { pending.shift(startingAt: last, by: delta) }
        add(start..<letters.count - end)
        if let skipped = session.skippedRange.flatMap({ Range($0) }) {
            session.skippedRange = nil
            if let kept = untouched(skipped) { add(kept) }
        }
    }

    private mutating func check(_ seen: Range<Int>, typingAt caret: Int?, _ checker: LoomSpellingChecker) {
        let waiting = pending.intersection(IndexSet(integersIn: seen.clamped(to: letters.indices)))
        guard let wanted = waiting.rangeView.first else { return }
        let found = checker.check(letters, in: wanted, typingAt: caret, mostLetters: Self.mostLetters, longestTurn: Self.longestTurn)
        pending.remove(integersIn: found.checked)
        let flags = session.classifyResults(found.misspellings.map { .spelling(NSRange($0)) }, activeCaret: nil, textLength: letters.count).compactMap { Range($0.range) }
        if let typed = found.typed { session.skippedRange = NSRange(typed) }
        marks = (marks.filter { !$0.overlaps(found.checked) } + flags).sorted { $0.lowerBound < $1.lowerBound }
    }
}

extension Field {
    static func checksSpelling(_ e: Element) -> Bool { multiline(e) && !secret(e) }
}

extension FieldLayout {
    var visible: Range<Int> {
        guard !edit.text.isEmpty else { return 0..<0 }
        let text = edit.text, bytes = text.utf8.count
        let row = max(1, block.height), last = block.lines - 1
        func line(_ y: CGFloat, _ more: Double) -> Int { Int(max(0, min(Double(last), (Double(y) - top) / row + more))) }
        func offset(_ byte: Int) -> Int { text.utf8.index(text.startIndex, offsetBy: max(0, min(bytes, byte - prefix))).utf16Offset(in: text) }
        let first = line(area.minY, -2), end = line(area.maxY, 2)
        return (first == 0 ? 0 : offset(block.start(first)))..<(end >= last ? edit.length : offset(block.end(end)))
    }

    func dots(under marks: [Range<Int>]) -> [CGRect] {
        let visible = visible
        return marks.filter { $0.overlaps(visible) }.flatMap(rects).filter { $0.maxY > area.minY && $0.minY < area.maxY }.flatMap { line in
            LoomTextCheckingSession.underlineDotRects(lineMinY: Double(line.minY), lineMaxY: Double(line.maxY), baselineOffsetY: block.ascent, boundsMinX: Double(line.minX),
                                                      boundsMaxX: Double(line.maxX), insetX: 0, originY: 0).map { CGRect(x: $0.origin.x, y: $0.origin.y, width: $0.size.width, height: $0.size.height) }
        }
    }
}

extension Painter {
    static let misspelled = (light: Ink(rgb: 0xFF3B30), dark: Ink(rgb: 0xFF453A))
}

final class SpelledField {
    private(set) weak var element: Element?
    var spelling = FieldSpelling()
    fileprivate(set) var typed = FieldSpelling.Typed(text: "", selection: 0..<0)
    fileprivate(set) var seen = 0..<0
    fileprivate(set) var isLeft = false
    /// The page is asked what it shows until the answer stays, and again when it or the field changes, not on every frame.
    fileprivate var shownAt: UInt64?
    fileprivate var isSettled = false
    fileprivate(set) var queries = 0

    init(_ element: Element) { self.element = element }
}

extension Screen {
    private var spelledEditor: (element: Element, shown: RenderedField)? {
        guard let shown = spelledField, let e = rustFieldElement, Field.checksSpelling(e) else { return nil }
        return (e, shown)
    }

    @discardableResult
    func followSpelling(_ speller: LoomSpellingChecker) -> SpelledField? {
        let editor = spelledEditor
        painter.spelled.removeAll { $0.element == nil }
        for field in painter.spelled where !field.isLeft && field.element !== editor?.element {
            field.isLeft = true
            field.spelling.update(field.typed, speller, seen: 0..<0, isLeft: true)
        }
        guard let (e, shown) = editor else { return nil }
        let known = painter.spelled.first { $0.element === e }, selection = Int(min(shown.anchor, shown.caret))..<Int(max(shown.anchor, shown.caret))
        let revision = hostedPage?.frameRevision
        let isSame = known.map { !$0.isLeft && $0.shownAt == revision && $0.typed.selection == selection && $0.typed.isMarked == (shown.marked != nil) && $0.typed.text == shown.text } == true
        if isSame, let known, known.isSettled, !known.spelling.waits(in: known.seen) { return known }
        guard let (seen, isTyping) = seenSpelling() else { return nil }
        let field = known ?? SpelledField(e)
        if known == nil { painter.spelled.append(field) }
        field.isSettled = isSame && field.seen == seen
        (field.isLeft, field.seen, field.shownAt) = (false, seen, revision)
        field.queries += 1
        field.typed = .init(text: shown.text, selection: selection, isMarked: shown.marked != nil, isTyping: isTyping)
        return field
    }

    func checkSpelling(_ page: RustHostedPage) {
        guard let speller = Self.speller, let handle = page.handle else { return }
        let active = followSpelling(speller)
        var known: [ObjectIdentifier: [Value]] = [:], changed = false
        for field in painter.spelled {
            guard let e = field.element, fieldIsVisible(e) else { continue }
            if field === active || field.spelling.needsUpdate(speller, seen: field.seen) { field.spelling.update(field.typed, speller, seen: field.seen, isLeft: field.isLeft) }
            if field.spelling.waits(in: field.seen), !field.typed.isMarked { painter.again(1.0 / 60) }
            guard field.spelling.sent != handle, let way = runtime.pagePath(to: e, &known) else { continue }
            let marks = field.spelling.marks.map { Value.list([.int($0.lowerBound), .int($0.upperBound)]) }
            if page.observe([.string("spelling"), .list(way), .string(marks.isEmpty ? "" : field.spelling.text), .list(marks)]) != nil { (field.spelling.sent, changed) = (handle, true) }
        }
        if changed { _ = page.tick() }
        if let field = painter.field, field.edit.selection.isEmpty, painter.glass.keyWindow(),
           var reply = page.observe([.string("fieldWake"), .double(field.since)]), let delay = reply.double() { painter.again(delay) }
        if let wake = painter.wake { RenderWindows.current.wake(after: wake, reason: 106) }
    }

    func spellingMenu(_ e: Element, over offset: Int?, at p: CGPoint, enabled: Set<EditMenu.Command>) -> EditMenu? {
        guard let speller = Self.speller, Field.checksSpelling(e), let field = followSpelling(speller), field.element === e else { return nil }
        field.spelling.update(field.typed, speller)
        let offset = offset ?? field.typed.selection.upperBound
        guard let range = field.spelling.marks.first(where: { $0.lowerBound <= offset && offset <= $0.upperBound }) else { return nil }
        let word = (field.typed.text as NSString).substring(with: NSRange(range)), room = Int((Double(top.size.height) - EditMenu.spellingHeight) / EditMenu.row)
        let waiting = EditMenu(at: p, commands: EditMenu.Misspelling(range: range, word: word, guesses: []).commands + EditMenu.Command.editing, enabled: [], in: top.size, rightToLeft: rightToLeft)
        openMenu = waiting
        speller.suggestions(for: word, limit: min(TextEditorMenuPolicy.maxSpellingGuesses, max(1, room)), isWanted: { [weak self, weak panel = waiting.panel] in panel != nil && self?.openMenu?.panel === panel }) { [weak self, weak panel = waiting.panel] guesses in
            guard let self, let panel, self.openMenu?.panel === panel else { return }
            let miss = EditMenu.Misspelling(range: range, word: word, guesses: guesses)
            self.openMenu = EditMenu(at: p, commands: miss.commands + EditMenu.Command.editing, enabled: enabled.union(miss.commands).subtracting([.noGuesses]), misspelling: miss, on: self)
            RenderWindows.holding(self.top).perform { requestHostFrame(165) }
        }
        return openMenu
    }

    func choose(_ command: EditMenu.Command, for misspelling: EditMenu.Misspelling) -> Bool {
        guard let speller = Self.speller, let shown = activeEditor, misspelling.range.upperBound <= shown.text.utf16.count,
              (shown.text as NSString).substring(with: NSRange(misspelling.range)) == misspelling.word else { return false }
        switch command {
        case let .guess(word): edit(0, session: shown.session, range: misspelling.range, text: word, selected: nil)
        case .ignoreSpelling: speller.ignore(misspelling.word)
        case .learnSpelling: speller.learn(misspelling.word)
        default: return false
        }
        return true
    }
}
#endif
