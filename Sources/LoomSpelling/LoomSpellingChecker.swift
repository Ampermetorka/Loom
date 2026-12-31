import CLoomBridge
import LoomBridge

public struct LoomSpellingCheck: Equatable, Sendable {
    public let checked: Range<Int>
    public let misspellings: [Range<Int>]
    public let typed: Range<Int>?
}

public final class LoomSpellingChecker {
    public typealias Work = (_ find: @escaping @Sendable () -> [UInt32], _ done: @escaping ([UInt32]) -> Void) -> Void

    public var onChange: (() -> Void)?
    public private(set) var revision = 0
    var heard: (@Sendable ([UInt16]) -> Void)?
    private let speller: LoomBridgeObject
    private let work: Work?

    public init?(_ id: UInt64, work: Work? = nil) {
        guard let speller = try? LoomBridgeObject(LoomBridgeAnswer(id: id, length: 0, state: LOOM_BRIDGE_DONE)) else { return nil }
        (self.speller, self.work) = (speller, work)
    }

    public func misspellings(in text: String) -> [Range<Int>] {
        let letters = Array(text.utf16)
        return check(letters, in: letters.indices).misspellings
    }

    public func check(_ letters: [UInt16], in range: Range<Int>, typingAt caret: Int? = nil, mostLetters: Int = .max, longestTurn: UInt64 = .max, place: LoomBridgeObject? = nil,
                      isWanted: @escaping @Sendable () -> Bool = { true }) -> LoomSpellingCheck {
        let find = { @Sendable [speller, heard] (letters: [UInt16], range: Range<Int>, waits: Bool, place: LoomBridgeObject?) in
            heard?(letters)
            return (try? speller.use { loom_spelling_check($0, letters, letters.count, range.lowerBound, range.upperBound, caret ?? .max, mostLetters, longestTurn, waits, place?.id ?? 0) }.numbers()) ?? []
        }
        let found = find(letters, range, work == nil, place).map(Int.init)
        guard found.count > 5 else { return LoomSpellingCheck(checked: range, misspellings: [], typed: nil) }
        if let work {
            if found[1] != 0 { work({ isWanted() ? find(letters, range, true, place) : find([32], 0 ..< 1, true, nil) }) { [weak self] in self?.follow($0) } }
        } else {
            follow([UInt32(found[0])])
        }
        return LoomSpellingCheck(checked: found[2] ..< found[3], misspellings: stride(from: 6, to: found.count - 1, by: 2).map { found[$0] ..< found[$0 + 1] },
                                 typed: found[4] < Int(UInt32.max) ? found[4] ..< found[5] : nil)
    }

    package func check(page: UInt64, focused: Bool, at offset: Int? = nil) -> LoomPageSpelling {
        let result = speller.use { loom_page_spell(page, $0, revision, work == nil, focused, offset != nil, offset ?? 0) }
        if let work {
            if result.waiting {
                work({ @Sendable [speller] in
                    (try? speller.use { loom_spelling_check($0, [], 0, 0, 0, .max, .max, .max, true, 0) }.numbers()) ?? []
                }) { [weak self] in self?.follow($0) }
            }
        } else { follow([UInt32(result.revision)]) }
        return result
    }

    public func suggestions(for word: String, limit: Int = 8, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping ([String]) -> Void) {
        search(Array(word.utf16), limit, isWanted) { done(Array($0.dropFirst())) }
    }

    package func correction(at place: LoomBridgeObject, isWanted: @escaping @Sendable () -> Bool = { true }, done: @escaping (String?) -> Void) {
        search([], 8, isWanted, place: place) { done($0.first.flatMap { $0.isEmpty ? nil : $0 }) }
    }

    public func ignore(_ word: String) { accept(word, keeps: false) }

    public func learn(_ word: String) { accept(word, keeps: true) }

    private func search(_ letters: [UInt16], _ limit: Int, _ isWanted: @escaping @Sendable () -> Bool, place: LoomBridgeObject? = nil, _ done: @escaping ([String]) -> Void) {
        let find = { @Sendable [speller, heard] () -> [UInt32] in
            guard isWanted() else { return [] }
            heard?(letters)
            return (try? speller.use { loom_spelling_suggestions($0, letters, letters.count, max(0, limit), false, false, place?.id ?? 0) }.numbers()) ?? []
        }
        let read = { (found: [UInt32]) in
            done(String(decoding: found.map { UInt16(truncatingIfNeeded: $0) }, as: UTF16.self).split(separator: "\n", omittingEmptySubsequences: false).dropLast().map(String.init))
        }
        if let work { work(find, read) } else { read(find()) }
    }

    private func accept(_ word: String, keeps: Bool) {
        let letters = Array(word.utf16)
        heard?(letters)
        follow((try? speller.use { loom_spelling_suggestions($0, letters, letters.count, 0, true, keeps, 0) }.numbers()) ?? [])
    }

    private func follow(_ found: [UInt32]) {
        guard let new = found.first.map(Int.init), new > revision else { return }
        revision = new
        onChange?()
    }
}
