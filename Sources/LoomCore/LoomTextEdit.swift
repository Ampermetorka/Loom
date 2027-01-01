import CLoomBridge
import LoomBridge
public struct LoomTextEdit: Sendable {
    public let text: String

    public init(_ text: String = "", multiline: Bool = false) {
        self.text = text
    }

    public var length: Int { text.utf16.count }

    public subscript(range: Range<Int>) -> String {
        let range = snapped(range)
        return String(text[index(range.lowerBound)..<index(range.upperBound)])
    }

    private func index(_ offset: Int) -> String.Index {
        let at = text.utf16.index(text.startIndex, offsetBy: max(0, min(length, offset)))
        return at.samePosition(in: text.unicodeScalars) ?? text.unicodeScalars.index(before: text.unicodeScalars.index(after: at))
    }

    public func snapped(_ offset: Int) -> Int { index(offset).utf16Offset(in: text) }

    public func snapped(_ range: Range<Int>) -> Range<Int> {
        let start = snapped(range.lowerBound)
        return start..<max(start, snapped(range.upperBound))
    }
}

public struct LoomFieldTextRuns: Equatable, Sendable {
    public struct Run: Equatable, Sendable {
        public let line: Int
        public let joinsPrevious: Bool
        public fileprivate(set) var isBackwards: Bool
        public fileprivate(set) var bytes: Range<Int>
        public fileprivate(set) var characters: [UInt8] = []
        public fileprivate(set) var words: [UInt8] = []
        public fileprivate(set) var endsWithBreak = false
        fileprivate let offset: Int
        fileprivate var units: [UInt8] = []

        fileprivate func offset(before character: Int) -> Int { units.prefix(max(0, character)).reduce(offset) { $0 + Int($1) } }

        fileprivate func holds(_ caret: Int) -> Bool {
            let end = offset(before: units.count)
            return offset <= caret && (caret < end || caret == end && !endsWithBreak)
        }
    }

    public struct Position: Equatable, Sendable {
        public let run: Int
        public let character: Int

        public init(run: Int, character: Int) {
            self.run = run
            self.character = character
        }
    }

    public static let longestRun = Int(UInt8.max)

    public let runs: [Run]

    public init(_ text: String, lineStarts: [Int], isBackwards: ((_ line: Int, _ bytes: Range<Int>) -> Bool)? = nil) {
        var backwards: [Int64] = []
        if let isBackwards {
            var line = 0, byte = 0
            for scalar in text.unicodeScalars {
                while line + 1 < lineStarts.count, lineStarts[line + 1] <= byte { line += 1 }
                let end = byte + UTF8.width(scalar)
                if isBackwards(line, byte..<end) { backwards.append(Int64(byte)) }
                byte = end
            }
        }
        let starts = lineStarts.map(Int64.init)
        let answer = loom_field_text_runs(text, text.utf8.count, starts, starts.count, backwards, backwards.count)
        runs = (try? answer.bytes()).flatMap { Self.decode(LoomRustReader($0)) } ?? [
            Run(line: 0, joinsPrevious: false, isBackwards: false, bytes: 0..<0, offset: 0)
        ]
    }

    package init?(reading input: inout LoomRustReader) {
        guard let n = input.count(), let part = input.slice(n), let result = Self.decode(part) else { return nil }
        runs = result
    }

    private static func decode(_ input: LoomRustReader) -> [Run]? {
        var r = input, runs: [Run] = []
        while !r.isAtEnd {
            guard let line = r.count(), let start = r.count(), let end = r.count(), start <= end, let offset = r.count(), let flags = r.count(),
                  let n = r.count(), n <= longestRun, let m = r.count(), m <= n, let characters = r.take(n), let units = r.take(n), let words = r.take(m) else { return nil }
            runs.append(Run(line: line, joinsPrevious: flags & 1 != 0, isBackwards: flags & 2 != 0, bytes: start..<end, characters: characters,
                            words: words, endsWithBreak: flags & 4 != 0, offset: offset, units: units))
        }
        return runs.isEmpty ? nil : runs
    }

    public func position(of offset: Int, line: Int? = nil) -> Position {
        let index = runs.lastIndex { $0.line == line && $0.holds(offset) } ?? runs.lastIndex { $0.offset <= offset } ?? 0
        var end = runs[index].offset
        let character = runs[index].units.prefix { unit in
            end += Int(unit)
            return end <= offset
        }.count
        return Position(run: index, character: character)
    }

    public func offsets(in run: Int) -> [Int] {
        guard runs.indices.contains(run) else { return [] }
        return runs[run].units.reduce(into: [runs[run].offset]) { $0.append($0[$0.count - 1] + Int($1)) }
    }

    public func offset(of position: Position) -> (offset: Int, line: Int)? {
        guard runs.indices.contains(position.run) else { return nil }
        let run = runs[position.run]
        return (run.offset(before: position.character), run.line)
    }
}
