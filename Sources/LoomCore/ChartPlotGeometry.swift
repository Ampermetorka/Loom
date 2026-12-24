import Foundation

public struct ChartPlotInput {
    public let data: ChartData
    public let type: ChartType
    public let size: CGSize
    public let scale: CGFloat
    public let range: ClosedRange<Double>
    public let left: ClosedRange<Double>
    public let right: ClosedRange<Double>?
    public let weights: [Double]
    public var hoveredIndex: Int? = nil
    public var preview = false

    public init(data: ChartData, type: ChartType, size: CGSize, scale: CGFloat, range: ClosedRange<Double>,
                 left: ClosedRange<Double>, right: ClosedRange<Double>?, weights: [Double],
                 hoveredIndex: Int? = nil, preview: Bool = false) {
        self.data = data
        self.type = type
        self.size = size
        self.scale = scale
        self.range = range
        self.left = left
        self.right = right
        self.weights = weights
        self.hoveredIndex = hoveredIndex
        self.preview = preview
    }
}

public struct ChartSeriesPath<Path> {
    public let seriesIndex: Int
    public let path: Path
    public var stroke = false
    public var underlay: Path? = nil
    public var highlight: Path? = nil
}

public protocol ChartPathBuilder {
    associatedtype Path
    static func polyline(_ points: [CGPoint], closed: Bool) -> Path
    static func outline(_ line: Path, step: Bool) -> Path
    static func underlay(_ line: Path, end: CGPoint, start: CGPoint) -> Path?
    static func rectangles(_ rects: [CGRect]) -> Path
    static func rectangle(_ rect: CGRect) -> Path
}

private struct ChartPlane {
    struct Vertical {
        let height: CGFloat, lower: Double, scale: CGFloat

        func callAsFunction(_ y: Double) -> CGFloat { height - (y - lower) * scale }
    }

    let lo: Double
    let xScale: Double
    let height: CGFloat

    func x(_ x: Double) -> CGFloat { (x - lo) * xScale }

    func vertical(_ range: ClosedRange<Double>) -> Vertical {
        Vertical(height: height, lower: range.lowerBound, scale: height / max(1e-9, range.upperBound - range.lowerBound))
    }

    @inline(never)
    func line(_ values: [Double], in range: ClosedRange<Double>) -> [CGFloat] {
        let map = vertical(range)
        var line = [CGFloat](repeating: 0, count: values.count)
        for (column, value) in values.enumerated() { line[column] = map(value) }
        return line
    }

    @inline(never)
    func points(_ xs: [Double], _ ys: [Double], at samples: some Collection<Int>, in range: ClosedRange<Double>, stepInterval: Double?) -> [CGPoint] {
        guard let first = samples.first else { return [] }
        let map = vertical(range)
        var place = 0
        guard let stepInterval else {
            var points = [CGPoint](repeating: .zero, count: samples.count)
            for sample in samples {
                points[place] = CGPoint(x: x(xs[sample]), y: map(ys[sample]))
                place &+= 1
            }
            return points
        }
        var points = [CGPoint](repeating: .zero, count: samples.count * 2)
        var previous = x(xs[first] - stepInterval)
        for sample in samples {
            let x = x(xs[sample]), y = map(ys[sample])
            points[place] = CGPoint(x: previous, y: y)
            points[place &+ 1] = CGPoint(x: x, y: y)
            previous = x
            place &+= 2
        }
        return points
    }

    @inline(never)
    static func band(_ columns: [CGFloat], from base: [CGFloat], to line: [CGFloat]) -> [CGPoint] {
        let count = columns.count
        var points = [CGPoint](repeating: .zero, count: count * 2)
        guard base.count == count, line.count == count else { return [] }
        for column in 0..<count {
            points[column] = CGPoint(x: columns[column], y: line[column])
            points[count &* 2 &- 1 &- column] = CGPoint(x: columns[column], y: base[column])
        }
        return points
    }
}

public final class ChartPlotLayout<Builder: ChartPathBuilder> {
    public typealias ChartPlotPath = ChartSeriesPath<Builder.Path>

    public init() {}

    private static var maximumOutlinedSamples: Int { 128 }

    private struct BarKey: Equatable {
        let data: ChartData
        let type: ChartType
        let size: CGSize
        let columns: Int
        let range: ClosedRange<Double>
        let left: ClosedRange<Double>
        let weights: [Double]
    }

    private struct BarPlot {
        let key: BarKey
        let paths: [ChartPlotPath]
        let positions: [ChartBarColumn]
        let active: [Int]
    }

    private var sampleIndices: [Int] = []
    private var columnRuns: [Range<Int>] = []
    private var barPlot: BarPlot?

    public func makePaths(_ input: ChartPlotInput) -> [ChartPlotPath] {
        let size = input.size
        var paths: [ChartPlotPath] = []
        if input.type != .bars && input.type != .stackedBars {
            barPlot = nil
            paths.reserveCapacity(input.data.series.count)
        }
        let data = input.data
        let leading = input.type.usesTrailingBuckets ? data.stepInterval : 0
        let xStart = data.xMin - leading
        let span = max(1e-9, data.xMax - xStart)
        let lo = xStart + input.range.lowerBound * span
        let hi = xStart + input.range.upperBound * span
        let xScale = size.width / max(1e-9, hi - lo)
        let window = ChartMath.visibleIndexWindow(x: data.x, range: input.range, leadingInterval: leading)
        let columns = max(1, Int(ceil(size.width * input.scale)))

        let plane = ChartPlane(lo: lo, xScale: xScale, height: size.height)

        switch input.type {
        case .line, .area, .step:
            let step = input.type == .step
            let stroke = input.preview || window.count > min(columns, Self.maximumOutlinedSamples)
            if window.count > columns {
                ChartMath.pixelColumnRuns(x: data.x, window: window, lowerX: lo, upperX: hi, columns: columns, into: &columnRuns)
            }
            for (index, series) in data.series.enumerated() where input.weights[index] > 0.005 {
                let range = index == 1 ? input.right ?? input.left : input.left
                let interval = step ? data.stepInterval : nil
                let points: [CGPoint]
                if window.count <= columns, series.values.count >= window.upperBound {
                    points = plane.points(data.x, series.values, at: window, in: range, stepInterval: interval)
                } else {
                    if !columnRuns.isEmpty, series.values.count >= window.upperBound {
                        ChartMath.pixelColumnSamples(y: series.values, runs: columnRuns, preserveColumnEndpoints: step, into: &sampleIndices)
                    } else {
                        ChartMath.pixelColumnSamples(x: data.x, y: series.values, window: window, lowerX: lo, upperX: hi, columns: columns,
                                                     preserveColumnEndpoints: step, into: &sampleIndices)
                    }
                    points = plane.points(data.x, series.values, at: sampleIndices, in: range, stepInterval: interval)
                }
                guard let first = points.first, let last = points.last, points.count > 1 else { continue }
                let line = Builder.polyline(points, closed: false)
                let path = stroke ? line : Builder.outline(line, step: step)
                var underlay: Builder.Path?
                if input.type == .area && !input.preview {
                    underlay = Builder.underlay(line, end: CGPoint(x: last.x, y: size.height),
                                                start: CGPoint(x: first.x, y: size.height))
                }
                paths.append(ChartPlotPath(seriesIndex: index, path: path, stroke: stroke, underlay: underlay))
            }

        case .stackedArea, .percent:
            let normalized = input.type == .percent
            let (xs, bands) = ChartMath.decimateStacked(x: data.x, series: data.series, weights: input.weights, window: window, maxBuckets: columns, normalized: normalized)
            let range = normalized ? 0.0...100.0 : input.left
            if xs.count >= 2 {
                let columns = xs.map(plane.x)
                var base: (index: Int, line: [CGFloat]) = (-1, plane.line([Double](repeating: 0, count: xs.count), in: range))
                for index in bands.indices where input.weights[index] > 0.005 {
                    if base.index != index - 1 { base.line = plane.line(bands[index - 1], in: range) }
                    let line = plane.line(bands[index], in: range)
                    let path = Builder.polyline(ChartPlane.band(columns, from: base.line, to: line), closed: true)
                    paths.append(ChartPlotPath(seriesIndex: index, path: path))
                    base = (index, line)
                }
            }

        case .bars, .stackedBars:
            return makeBarPaths(input, window: window, columns: columns, plane: plane)

        case .pie:
            break
        }
        return paths
    }

    private func makeBarPaths(_ input: ChartPlotInput, window: Range<Int>, columns: Int, plane: ChartPlane) -> [ChartPlotPath] {
        let data = input.data
        let key = BarKey(data: data, type: input.type, size: input.size, columns: columns, range: input.range,
                         left: input.left, weights: input.weights)
        let plot: BarPlot
        if !input.preview, let barPlot, barPlot.key == key {
            plot = barPlot
        } else {
            plot = buildBarPlot(input, key: key, window: window, plane: plane)
            if !input.preview { barPlot = plot }
        }
        var paths = plot.paths
        guard let index = input.hoveredIndex, data.x.indices.contains(index), let position = Self.barPosition(holding: data.x[index], at: index, in: plot.positions) else { return paths }
        for (slot, rects) in Self.barRects(input, [position], active: plot.active, plane: plane).enumerated() {
            if let rect = rects.first { paths[slot].highlight = Builder.rectangle(rect) }
        }
        return paths
    }

    private func buildBarPlot(_ input: ChartPlotInput, key: BarKey, window: Range<Int>, plane: ChartPlane) -> BarPlot {
        let data = input.data
        let columns = ChartMath.barColumns(x: data.x, series: data.series, weights: input.weights, window: window, maxBuckets: key.columns, stepInterval: data.stepInterval)
        let active = data.series.indices.filter { input.weights[$0] > 0.005 }
        let rects = Self.barRects(input, columns, active: active, plane: plane)
        let paths = zip(active, rects).map { ChartPlotPath(seriesIndex: $0, path: Builder.rectangles($1)) }
        return BarPlot(key: key, paths: paths, positions: !input.preview || input.hoveredIndex != nil ? columns : [], active: active)
    }

    private static func barRects(_ input: ChartPlotInput, _ columns: [ChartBarColumn], active: [Int], plane: ChartPlane) -> [[CGRect]] {
        let map = plane.vertical(input.left), stacked = input.type == .stackedBars
        let slots = columns.map { column -> (left: CGFloat, width: CGFloat) in
            let left = plane.x(column.x - column.width)
            return (left, max(1, plane.x(column.x) - left))
        }
        var sums = [Double](repeating: 0, count: stacked ? columns.count : 0)
        var bottoms = [CGFloat](repeating: map(0), count: stacked ? columns.count : 0)
        return active.enumerated().map { slot, index in
            let values = input.data.series[index].values, weight = input.weights[index]
            var rects: [CGRect] = []
            rects.reserveCapacity(columns.count)
            for column in columns.indices {
                let value = max(0, values[columns[column].index]) * weight
                guard value > 0 else { continue }
                let (left, width) = slots[column]
                if stacked {
                    let bottom = bottoms[column], sum = sums[column] + value, top = map(sum)
                    sums[column] = sum
                    bottoms[column] = top
                    rects.append(CGRect(x: left, y: top, width: width + (input.preview ? 0.3 : 0.35), height: max(0.5, bottom - top)))
                } else {
                    let gap: CGFloat = width > 4 ? 1 : 0
                    let barWidth = max(1, (width - gap * CGFloat(active.count + 1)) / CGFloat(max(1, active.count)))
                    let top = map(value)
                    rects.append(CGRect(x: left + gap + CGFloat(slot) * (barWidth + gap), y: top, width: barWidth, height: max(0.5, input.size.height - top)))
                }
            }
            return rects
        }
    }

    private static func barPosition(holding x: Double, at index: Int, in positions: [ChartBarColumn]) -> ChartBarColumn? {
        var lower = 0
        var upper = positions.count
        while lower < upper {
            let middle = lower + (upper - lower) / 2
            if positions[middle].x < x { lower = middle + 1 }
            else { upper = middle }
        }
        guard lower < positions.count else { return nil }
        let position = positions[lower]
        return position.index == index || x > position.x - position.width ? position : nil
    }
}
