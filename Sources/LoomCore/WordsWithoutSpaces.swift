import CLoomBridge
import Foundation

extension LoomTextEdit {
    private static let edges = try? NSRegularExpression(pattern: "\\b", options: .useUnicodeWordBoundaries)

    package static func dictionaryCuts(_ text: String) -> [Int] {
        let length = text.utf16.count
        guard text.utf8.count != length else { return [] }
        return edges?.matches(in: text, range: NSRange(location: 0, length: length)).map { $0.range.location } ?? []
    }

    enum Boundary: UInt32 {
        case word = 1, step, dictionary, advance, doubleClick, before, after, erase, character, index, offset
    }

    func boundary(_ action: Boundary, _ offset: Int, forward: Bool = false, windows: Bool = false) -> Range<Int>? {
        let cuts = action == .dictionary || action == .advance || action == .doubleClick ? Self.dictionaryCuts(text) : []
        let range = withEditor { id, bytes in
            loom_field_unit(id, bytes, bytes.count, cuts, cuts.count, max(0, offset), action.rawValue, forward, windows)
        }
        return range.start < 0 ? nil : range.start..<range.end
    }

    public func dictionaryWord(at offset: Int) -> Range<Int> { boundary(.dictionary, offset) ?? 0..<0 }

    public func dictionaryWord(from offset: Int, forward: Bool, on system: LoomSystem = .current) -> Int {
        boundary(.advance, offset, forward: forward, windows: system == .windows)?.lowerBound ?? offset
    }

    public func doubleClicked(at offset: Int) -> Range<Int>? { boundary(.doubleClick, offset) }
}
