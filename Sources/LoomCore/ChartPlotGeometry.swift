import CLoomBridge
import Foundation
import LoomBridge
import LoomGeometry

public struct ChartPlotInput: Equatable {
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

    public func highlighting(_ index: Int?) -> Self {
        var copy = self
        copy.hoveredIndex = index
        return copy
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

public final class ChartPlotLayout<Builder: ChartPathBuilder> {
    public typealias ChartPlotPath = ChartSeriesPath<Builder.Path>

    public init() {}

    private var bars: (input: ChartPlotInput, paths: [ChartPlotPath])?
    private var points: [CGPoint] = []
    private var rects: [CGRect] = []
    private lazy var kept = try? LoomBridgeObject(loom_charts_layout())

    public func makePaths(_ input: ChartPlotInput) -> [ChartPlotPath] {
        guard input.type.isBar else {
            bars = nil
            return makeLines(input)
        }
        let plain = input.hoveredIndex == nil ? input : input.highlighting(nil)
        var paths: [ChartPlotPath] = []
        if let bars, bars.input == plain {
            paths = bars.paths
        } else {
            draw(plain, on: &rects) { series, rects, _ in paths.append(ChartPlotPath(seriesIndex: series, path: Builder.rectangles(rects))) }
            if !input.preview { bars = (plain, paths) }
        }
        guard let index = input.hoveredIndex, input.data.x.indices.contains(index), let shapes = fill(&rects, input)?.shapes else { return paths }
        var place = 1
        for shape in 0..<shapes {
            let count = Int(rects[place].minY)
            if count > 0 { paths[shape].highlight = Builder.rectangle(rects[place + 1]) }
            place += 1 + count
        }
        return paths
    }

    private func makeLines(_ input: ChartPlotInput) -> [ChartPlotPath] {
        let isBand = input.type == .stackedArea || input.type == .percent, isFilled = input.type == .area && !input.preview
        var paths: [ChartPlotPath] = []
        paths.reserveCapacity(input.data.series.count)
        draw(input, on: &points) { series, points, stroke in
            let line = Builder.polyline(points, closed: isBand)
            let path = stroke || isBand ? line : Builder.outline(line, step: input.type == .step)
            var underlay: Builder.Path?
            if isFilled, let first = points.first, let last = points.last {
                underlay = Builder.underlay(line, end: CGPoint(x: last.x, y: input.size.height), start: CGPoint(x: first.x, y: input.size.height))
            }
            paths.append(ChartPlotPath(seriesIndex: series, path: path, stroke: stroke, underlay: underlay))
        }
        return paths
    }

    private func draw<Spot: ChartSpot>(_ input: ChartPlotInput, on sheet: inout [Spot], _ visit: (Int, [Spot], Bool) -> Void) {
        guard let (shapes, stroke, layout) = fill(&sheet, input) else { return }
        var next = sheet[1].origin, first = 2
        for _ in 0..<shapes {
            let end = first + Int(next.y)
            visit(Int(next.x), Array(sheet[first..<end]), stroke)
            next = sheet[end].origin
            first = end + 1
        }
        while next.x >= 0 {
            var spots = [Spot](repeating: .zero, count: Int(next.y))
            let series = Int(next.x), following = Spot.next(layout, input, &spots)
            visit(series, spots, stroke)
            next = CGPoint(x: following.x, y: following.y)
        }
    }

    private func fill<Spot: ChartSpot>(_ sheet: inout [Spot], _ input: ChartPlotInput) -> (shapes: Int, stroke: Bool, layout: LoomBridgeObject?)? {
        let right = input.right ?? input.left, isBar = input.type.isBar
        let layout = input.preview || !isBar && input.data.count <= 4096 ? nil : kept
        let frame = LoomChartFrame(width: input.size.width, height: input.size.height, scale: input.scale, lower: input.range.lowerBound,
                                   upper: input.range.upperBound, bottom: input.left.lowerBound, top: input.left.upperBound,
                                   right_bottom: right.lowerBound, right_top: right.upperBound, hovered: input.hoveredIndex ?? 0,
                                   kind: input.type.number, highlights: input.hoveredIndex != nil, preview: input.preview)
        let room = 2 + input.data.series.count * (1 + (isBar ? 1 : 2) * input.data.count)
        let count = min(room, input.preview ? 128 : 1024)
        if sheet.count < count { sheet = [Spot](repeating: .zero, count: count) }
        guard Spot.plot(layout, input, frame, &sheet) == LOOM_BRIDGE_DONE else { return nil }
        return (Int(sheet[0].origin.x), sheet[0].origin.y > 0, layout)
    }
}

private protocol ChartSpot {
    static var zero: Self { get }
    var origin: CGPoint { get }
    static func plot(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ frame: LoomChartFrame, _ sheet: inout [Self]) -> UInt32
    static func next(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ spots: inout [Self]) -> LoomChartPoint
}

extension CGPoint: ChartSpot {
    fileprivate var origin: CGPoint { self }

    fileprivate static func plot(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ frame: LoomChartFrame, _ sheet: inout [Self]) -> UInt32 {
        withExtendedLifetime(input.data.kept) { loom_charts_plot(layout?.id ?? 0, $0.id, frame, input.weights, input.weights.count, &sheet, sheet.count * 16) }
    }

    fileprivate static func next(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ spots: inout [Self]) -> LoomChartPoint {
        loom_charts_next(layout?.id ?? 0, input.weights, input.weights.count, &spots, spots.count * 16)
    }
}

extension CGRect: ChartSpot {
    fileprivate static func plot(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ frame: LoomChartFrame, _ sheet: inout [Self]) -> UInt32 {
        withExtendedLifetime(input.data.kept) { loom_charts_plot(layout?.id ?? 0, $0.id, frame, input.weights, input.weights.count, &sheet, sheet.count * 32) }
    }

    fileprivate static func next(_ layout: LoomBridgeObject?, _ input: ChartPlotInput, _ spots: inout [Self]) -> LoomChartPoint {
        loom_charts_next(layout?.id ?? 0, input.weights, input.weights.count, &spots, spots.count * 32)
    }
}
