import Foundation
import LoomGeometry

struct TextEditorMarks<Value: Equatable> {
    private(set) var runs: [(range: NSRange, value: Value)] = []

    mutating func set(_ value: Value, in range: NSRange) {
        guard range.length > 0 else { return }
        clear(range)
        insert((range, value), at: runs.prefixEnd { $0.range.location <= range.location })
    }

    mutating func clear(_ range: NSRange) {
        edit(range, length: range.length)
    }

    mutating func edit(_ range: NSRange, length: Int) {
        guard !runs.isEmpty, range.length > 0 || length > 0 else { return }
        let first = runs.prefixEnd { NSMaxRange($0.range) <= range.location }, end = runs.prefixEnd { $0.range.location < NSMaxRange(range) }
        runs.replaceSubrange(first..<end, with: runs[first..<end].flatMap { run -> [(range: NSRange, value: Value)] in
            let head = NSRange(location: run.range.location, length: max(0, range.location - run.range.location))
            let tail = NSRange(location: NSMaxRange(range), length: max(0, NSMaxRange(run.range) - NSMaxRange(range)))
            return [head, tail].filter { $0.length > 0 }.map { ($0, run.value) }
        })
        guard length != range.length else { return }
        let right = runs.prefixEnd { $0.range.location < NSMaxRange(range) }
        for index in right..<runs.count { runs[index].range.location += length - range.length }
        if length == 0, right < runs.count {
            let adjacent = runs.remove(at: right)
            insert(adjacent, at: right)
        }
    }

    func run(at index: Int) -> (range: NSRange, value: Value)? { runs.first { NSLocationInRange(index, $0.range) } }

    private mutating func insert(_ run: (range: NSRange, value: Value), at index: Int) {
        var run = run, index = index
        if index < runs.count, runs[index].value == run.value, NSMaxRange(run.range) == runs[index].range.location {
            run.range.length += runs.remove(at: index).range.length
        }
        if index > 0, runs[index - 1].value == run.value, NSMaxRange(runs[index - 1].range) == run.range.location {
            index -= 1
            run.range = NSUnionRange(runs.remove(at: index).range, run.range)
        }
        runs.insert(run, at: index)
    }
}
