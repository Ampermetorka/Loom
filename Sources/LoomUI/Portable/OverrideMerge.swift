import Foundation

public enum LoomTextMerge {
    public static let maxLines = 40_000
    public static let maxEdits = 1_500

    public struct Change: Equatable {
        public let oldStart: Int
        public let oldEnd: Int
        public let newStart: Int
        public let newEnd: Int
    }

    public static func lines(_ text: String) -> [String] {
        text.unicodeScalars.split(separator: "\n", omittingEmptySubsequences: false).map { String($0) }
    }

    final class Table {
        private var ids: [String: Int] = [:]
        private(set) var strings: [String] = []

        func encode(_ lines: [String]) -> [Int] {
            lines.map { line in
                if let id = ids[line] { return id }
                let id = strings.count
                ids[line] = id
                strings.append(line)
                return id
            }
        }

        func decode(_ ids: [Int]) -> [String] {
            ids.map { strings[$0] }
        }
    }

    public static func changes(from old: String, to new: String) -> [Change]? {
        let table = Table()
        return changes(table.encode(lines(old)), table.encode(lines(new)))
    }

    static func changes(_ a: [Int], _ b: [Int], recordFullReplacement: Bool = false) -> [Change]? {
        var prefix = 0
        while prefix < a.count, prefix < b.count, a[prefix] == b[prefix] { prefix += 1 }
        var suffix = 0
        while suffix < a.count - prefix, suffix < b.count - prefix, a[a.count - 1 - suffix] == b[b.count - 1 - suffix] { suffix += 1 }
        let x = Array(a[prefix ..< a.count - suffix])
        let y = Array(b[prefix ..< b.count - suffix])
        if x.isEmpty && y.isEmpty { return [] }
        let replacement = Change(oldStart: prefix, oldEnd: prefix + x.count, newStart: prefix, newEnd: prefix + y.count)
        if x.isEmpty || y.isEmpty { return [replacement] }
        guard x.count <= maxLines, y.count <= maxLines, abs(x.count - y.count) <= maxEdits, let script = editScript(x, y) else {
            return recordFullReplacement || prefix > 0 || suffix > 0 ? [replacement] : nil
        }
        var result: [Change] = []
        var i = 0
        var j = 0
        var index = 0
        while index < script.count {
            if script[index] == .equal {
                i += 1
                j += 1
                index += 1
                continue
            }
            let startI = i
            let startJ = j
            while index < script.count, script[index] != .equal {
                if script[index] == .delete { i += 1 } else { j += 1 }
                index += 1
            }
            result.append(Change(oldStart: prefix + startI, oldEnd: prefix + i, newStart: prefix + startJ, newEnd: prefix + j))
        }
        return result
    }

    enum Edit: UInt8 {
        case equal
        case delete
        case insert
    }

    static func editScript(_ a: [Int], _ b: [Int]) -> [Edit]? {
        let n = a.count
        let m = b.count
        let limit = min(n + m, maxEdits)
        let offset = limit + 1
        var v = [Int32](repeating: 0, count: 2 * limit + 3)
        var trace: [Int32] = []
        var distance: Int?
        search: for d in 0 ... limit {
            var k = -d
            while k <= d {
                var x: Int
                if k == -d || (k != d && v[offset + k - 1] < v[offset + k + 1]) {
                    x = Int(v[offset + k + 1])
                } else {
                    x = Int(v[offset + k - 1]) + 1
                }
                var y = x - k
                while x < n, y < m, a[x] == b[y] {
                    x += 1
                    y += 1
                }
                v[offset + k] = Int32(x)
                trace.append(Int32(x))
                if x >= n, y >= m {
                    distance = d
                    break search
                }
                k += 2
            }
        }
        guard let distance else { return nil }
        var script: [Edit] = []
        script.reserveCapacity(n + m)
        var x = n
        var y = m
        for d in stride(from: distance, through: 0, by: -1) {
            let previousRow = d * (d - 1) / 2
            func value(_ diagonal: Int) -> Int { Int(trace[previousRow + (diagonal + d - 1) / 2]) }
            let k = x - y
            let previousK: Int
            if k == -d || (k != d && value(k - 1) < value(k + 1)) {
                previousK = k + 1
            } else {
                previousK = k - 1
            }
            let previousX = d == 0 ? 0 : value(previousK)
            let previousY = d == 0 ? 0 : previousX - previousK
            while x > previousX, y > previousY {
                script.append(.equal)
                x -= 1
                y -= 1
            }
            if d > 0 {
                script.append(x == previousX ? .insert : .delete)
            }
            x = previousX
            y = previousY
        }
        return script.reversed()
    }

    public static func unifiedDiff(from old: String, to new: String, name: String, context: Int = 3) -> String? {
        let oldLines = lines(old)
        let newLines = lines(new)
        let table = Table()
        guard let changes = changes(table.encode(oldLines), table.encode(newLines), recordFullReplacement: true) else { return nil }
        if changes.isEmpty { return "" }
        var groups: [[Change]] = []
        for change in changes {
            if let last = groups.last?.last, change.oldStart - last.oldEnd <= 2 * context {
                groups[groups.count - 1].append(change)
            } else {
                groups.append([change])
            }
        }
        var out = "--- a/\(name)\n+++ b/\(name)\n"
        for group in groups {
            guard let first = group.first, let last = group.last else { continue }
            let oldLo = max(0, first.oldStart - context)
            let oldHi = min(oldLines.count, last.oldEnd + context)
            let newLo = first.newStart - (first.oldStart - oldLo)
            let newHi = last.newEnd + (oldHi - last.oldEnd)
            var body: [String] = []
            var position = oldLo
            for change in group {
                for line in oldLines[position ..< change.oldStart] { body.append(" " + line) }
                for line in oldLines[change.oldStart ..< change.oldEnd] { body.append("-" + line) }
                for line in newLines[change.newStart ..< change.newEnd] { body.append("+" + line) }
                position = change.oldEnd
            }
            for line in oldLines[position ..< oldHi] { body.append(" " + line) }
            out += "@@ -\(header(oldLo, oldHi - oldLo)) +\(header(newLo, newHi - newLo)) @@\n"
            out += body.joined(separator: "\n") + "\n"
        }
        return out
    }

    private static func header(_ start: Int, _ count: Int) -> String {
        "\(count == 0 ? start : start + 1),\(count)"
    }
}
