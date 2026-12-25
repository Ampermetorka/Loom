#if LOOM_PORTABLE
import Foundation
import LoomGeometry

struct LoomLayerCoverage {
    struct Run {
        let columns: Range<Int>
        let value: Float
    }

    let top: Int
    private(set) var runs: [Run] = []
    private var ends: [Int] = []

    init(top: Int) { self.top = top }

    var rows: Range<Int> { top ..< top + ends.count }
    var columns: Range<Int> { (runs.map(\.columns.lowerBound).min() ?? 0) ..< (runs.map(\.columns.upperBound).max() ?? 0) }

    func runs(in row: Int) -> Range<Int> {
        let index = row - top
        guard ends.indices.contains(index) else { return 0 ..< 0 }
        return (index > 0 ? ends[index - 1] : 0) ..< ends[index]
    }

    mutating func add(_ columns: Range<Int>, _ value: Float) {
        guard value > 0, !columns.isEmpty else { return }
        if runs.count > ends.last ?? 0, let last = runs.last, last.value == value, last.columns.upperBound == columns.lowerBound {
            runs[runs.count - 1] = Run(columns: last.columns.lowerBound ..< columns.upperBound, value: value)
        } else {
            runs.append(Run(columns: columns, value: value))
        }
    }

    mutating func endRow() { ends.append(runs.count) }

    mutating func repeatRow() {
        guard let last = rows.last else { return }
        for index in runs(in: last) { runs.append(runs[index]) }
        endRow()
    }

    var inLevels: LoomLayerCoverage {
        var result = LoomLayerCoverage(top: top)
        for row in rows {
            for index in runs(in: row) { result.add(runs[index].columns, Float(LoomPixelGrid.levels(SIMD4(repeating: runs[index].value * 255)).w) / 255) }
            result.endRow()
        }
        return result
    }

    func masked(by other: LoomLayerCoverage?) -> LoomLayerCoverage {
        guard let other else { return self }
        var result = LoomLayerCoverage(top: top)
        for row in rows {
            let theirs = other.runs(in: row)
            var first = theirs.lowerBound
            for index in runs(in: row) {
                let run = runs[index]
                while first < theirs.upperBound, other.runs[first].columns.upperBound <= run.columns.lowerBound { first += 1 }
                var next = first
                while next < theirs.upperBound, other.runs[next].columns.lowerBound < run.columns.upperBound {
                    result.add(run.columns.clamped(to: other.runs[next].columns), run.value * other.runs[next].value)
                    next += 1
                }
            }
            result.endRow()
        }
        return result
    }
}

struct LoomLayerSpans {
    private struct Column {
        var place = -1
        var full = 0
        var value: Float = 0
    }

    private struct Span {
        let from: CGFloat
        let to: CGFloat
        let head: Int
        let tail: Int
    }

    private let left: Int
    private let samples: Float
    private var columns: [Column]
    private var spans: [Span] = []
    private var edges: [Int] = []

    init(left: Int, width: Int, samples: Int) {
        (self.left, self.samples) = (left, Float(samples))
        columns = [Column](repeating: Column(), count: width)
    }

    private mutating func mark(_ column: Int, _ full: Int) {
        if columns[column].place < 0 {
            columns[column].place = 0
            edges.append(column)
        }
        columns[column].full += full
    }

    mutating func add(from: CGFloat, to: CGFloat) {
        let from = max(0, from), to = min(CGFloat(columns.count), to)
        guard to > from else { return }
        let span = Span(from: from, to: to, head: Int(from), tail: min(columns.count - 1, Int(to)))
        mark(span.head, 1)
        mark(span.tail, -1)
        spans.append(span)
    }

    mutating func move(to coverage: inout LoomLayerCoverage) {
        edges.sort()
        for place in edges.indices { columns[edges[place]].place = place }
        for span in spans {
            for place in columns[span.head].place ... columns[span.tail].place {
                let column = edges[place], part = min(span.to, CGFloat(column + 1)) - max(span.from, CGFloat(column))
                if part > 0 { columns[column].value += Float(part) / samples }
            }
        }
        var full = 0
        for place in edges.indices {
            let column = edges[place]
            coverage.add(left + column ..< left + column + 1, min(1, columns[column].value))
            full += columns[column].full
            if full > 0 { coverage.add(left + column + 1 ..< left + edges[place + 1], Float(full) / samples) }
            columns[column] = Column()
        }
        coverage.endRow()
        spans.removeAll(keepingCapacity: true)
        edges.removeAll(keepingCapacity: true)
    }
}
#endif
