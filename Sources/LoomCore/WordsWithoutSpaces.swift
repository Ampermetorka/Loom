import CLoomBridge
import Foundation

extension LoomTextEdit {
    private static let edges = try? NSRegularExpression(pattern: "\\b", options: .useUnicodeWordBoundaries)

    private static func dictionaryCuts(_ text: String) -> [Int] {
        let length = text.utf16.count
        guard text.utf8.count != length else { return [] }
        return edges?.matches(in: text, range: NSRange(location: 0, length: length)).map { $0.range.location } ?? []
    }

    private enum Boundary: UInt32 {
        case dictionary = 3, advance, doubleClick
    }

    private func boundary(_ action: Boundary, _ offset: Int, forward: Bool = false, windows: Bool = false) -> Range<Int>? {
        let cuts = Self.dictionaryCuts(text), bytes = Array(text.utf8)
        let range = loom_field_unit(bytes, bytes.count, cuts, cuts.count, max(0, offset), action.rawValue, forward, windows)
        return range.start < 0 ? nil : range.start..<range.end
    }

    public func dictionaryWord(at offset: Int) -> Range<Int> { boundary(.dictionary, offset) ?? 0..<0 }

    public func dictionaryWord(from offset: Int, forward: Bool, on system: LoomSystem = .current) -> Int {
        boundary(.advance, offset, forward: forward, windows: system == .windows)?.lowerBound ?? offset
    }

    public func doubleClicked(at offset: Int) -> Range<Int>? { boundary(.doubleClick, offset) }
}
