import Foundation
import LoomCompiler

enum CodeLineChanges {
    static func lines(from old: String, to new: String) -> Set<Int> {
        struct Lines {
            let text: String
            let ends: [String.Index]

            init(_ source: String) {
                var text = source
                text.makeContiguousUTF8()
                let bytes = text.utf8
                var ends: [String.Index] = []
                var start = bytes.startIndex
                while let newline = bytes[start...].firstIndex(of: 10) {
                    ends.append(newline)
                    start = bytes.index(after: newline)
                }
                ends.append(bytes.endIndex)
                self.text = text
                self.ends = ends
            }

            var count: Int { ends.count }

            subscript(line: Int) -> Substring {
                let start = line == 0 ? text.startIndex : text.utf8.index(after: ends[line - 1])
                return text[start..<ends[line]]
            }
        }

        let before = Lines(old)
        let after = Lines(new)
        var prefix = 0
        while prefix < before.count, prefix < after.count, before[prefix] == after[prefix] { prefix += 1 }
        guard prefix < before.count || prefix < after.count else { return [] }
        var suffix = 0
        while suffix < before.count - prefix, suffix < after.count - prefix, before[before.count - 1 - suffix] == after[after.count - 1 - suffix] { suffix += 1 }
        let first = min(prefix + 1, after.count)
        let last = max(first, after.count - suffix)
        return Set(first...last)
    }
}

enum CodeJSONCompletion {
    static func complete(_ text: String, cursor: Int, items: [LoomCompletionItem]) -> (range: NSRange, items: [LoomCompletionItem]) {
        let ns = text as NSString
        guard cursor >= 0, cursor <= ns.length else {
            return (NSRange(location: max(0, min(cursor, ns.length)), length: 0), [])
        }
        var i = cursor
        while i > 0 {
            let unit = ns.character(at: i - 1)
            if unit == 10 || unit == 13 { break }
            i -= 1
        }
        var start: Int?
        while i < cursor {
            let unit = ns.character(at: i)
            i += 1
            if unit == 34 {
                start = start == nil ? i : nil
            } else if unit == 92, start != nil {
                i += 1
            }
        }
        guard let start else { return (NSRange(location: cursor, length: 0), []) }
        let range = NSRange(location: start, length: cursor - start)
        let prefix = ns.substring(with: range).lowercased()
        return (range, prefix.isEmpty ? items : items.filter { $0.label.lowercased().hasPrefix(prefix) })
    }
}
