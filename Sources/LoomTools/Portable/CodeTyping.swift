import CLoomBridge
import Foundation
import LoomBridge

private extension NSRange {
    init(_ span: LoomCodeSpan) { self.init(location: span.location, length: span.length) }
}

struct CodeEdit: Equatable {
    var text: String?
    var range: NSRange?
    var selection: NSRange?
}

struct CodeTyping {
    enum Syntax: UInt8 {
        case loom, json, plain
    }

    private enum Action: UInt8 {
        case insertion, newline, emptyPair, comment, library
    }

    static let indentWidth = 4
    private static let bracketReach = 4097

    private let source: NSString
    private let syntax: Syntax

    init(_ source: String, syntax: Syntax) { self.init(source as NSString, syntax: syntax) }

    init(_ source: NSString, syntax: Syntax) { (self.source, self.syntax) = (source, syntax) }

    private func units(from start: Int = 0, to end: Int = .max) -> [UInt16] {
        let range = NSRange(location: start, length: max(0, min(end, source.length) - start))
        var units = [UInt16](repeating: 0, count: range.length)
        source.getCharacters(&units, range: range)
        return units
    }

    private func edit(_ action: Action, _ range: NSRange, _ typed: String = "") -> CodeEdit { edit(action, units(), syntax, range, typed) }

    private func edit(_ action: Action, _ text: [UInt16], _ syntax: Syntax, _ range: NSRange, _ typed: String = "") -> CodeEdit {
        let edit = loom_code_typing(syntax.rawValue, action.rawValue, text, text.count, range.location, range.length, typed, typed.utf8.count)
        return CodeEdit(text: edit.replaces ? (try? edit.text.bytes()).map { String(decoding: $0, as: UTF8.self) } : nil,
                        range: edit.ranged ? NSRange(edit.range) : nil, selection: edit.selects ? NSRange(edit.selection) : nil)
    }

    func insertion(of typed: Character, at caret: Int) -> CodeEdit {
        guard "()[]{}\"".contains(typed) else { return CodeEdit(text: String(typed)) }
        return edit(.insertion, NSRange(location: caret, length: 0), String(typed))
    }

    func emptyPair(around caret: Int) -> NSRange? {
        let start = max(0, caret - 1), near = units(from: start, to: caret + 1)
        guard edit(.emptyPair, near, .plain, NSRange(location: caret - start, length: 0)).range != nil else { return nil }
        return edit(.emptyPair, NSRange(location: caret, length: 0)).range
    }

    func newline(at caret: Int) -> CodeEdit {
        let line = source.lineRange(for: NSRange(location: caret, length: 0)), start = max(0, line.location - 2)
        let head = source.substring(with: NSRange(location: line.location, length: caret - line.location)).trimmingCharacters(in: .whitespaces)
        if let last = head.last, "([{".contains(last) { return edit(.newline, NSRange(location: caret, length: 0)) }
        return edit(.newline, units(from: start, to: NSMaxRange(line)), syntax, NSRange(location: caret - start, length: 0))
    }

    func commentToggle(_ selection: NSRange) -> CodeEdit { edit(.comment, selection) }
    func libraryImport(_ library: String, preserving selection: NSRange) -> CodeEdit { edit(.library, selection, library) }

    func matchingBrackets(at caret: Int, ignoring isIgnored: (Int) -> Bool) -> (Int, Int)? {
        let start = max(0, caret - Self.bracketReach), near = units(from: start, to: caret + Self.bracketReach)
        func step(_ search: LoomCodeBrackets, _ ignored: Bool) -> LoomCodeBrackets { loom_code_typing_brackets(near, near.count, caret - start, search, ignored) }
        var search = step(LoomCodeBrackets(), false)
        while search.step == 1 { search = step(search, isIgnored(start + search.at)) }
        return search.step == 2 ? (start + search.index, start + search.at) : nil
    }

    static func caret(inInserted snippet: String) -> Int? {
        let caret = loom_code_snippet_caret(snippet, snippet.utf8.count)
        return caret < 0 ? nil : caret
    }
}
