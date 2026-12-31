import Foundation

public protocol LoomFlowLine {
    var flowWidth: CGFloat { get }
    var flowsRightToLeft: Bool { get }
}

public struct LoomLineGrid: Equatable {
    public let lineHeight: CGFloat
    public let spacing: CGFloat
    private let lift: CGFloat
    private let fixedBaseline: CGFloat?

    public init(font: LoomFont, height: CGFloat, spacing: CGFloat, fixedHeight: CGFloat?) {
        if let fixedHeight {
            self.init(ascent: font.lineAscent, descent: font.lineDescent, fixedHeight: fixedHeight)
        } else {
            self.init(height: height, spacing: spacing, lift: LoomTextBaseline.lift(font, lineHeight: height, spacing: spacing))
        }
    }

    public init(height: CGFloat, spacing: CGFloat, lift: CGFloat = 0) {
        lineHeight = height
        self.spacing = spacing
        self.lift = lift
        fixedBaseline = nil
    }

    public init(ascent: CGFloat, descent: CGFloat, fixedHeight: CGFloat) {
        lineHeight = fixedHeight
        spacing = 0
        lift = 0
        fixedBaseline = (fixedHeight - (ascent + descent)) / 2 + ascent
    }

    public init(_ line: LoomFieldLine) {
        lineHeight = line.advance
        spacing = 0
        lift = 0
        fixedBaseline = line.baseline
    }

    public var advance: CGFloat { lineHeight + spacing }

    public func baseline(_ line: Int) -> CGFloat {
        if let fixedBaseline { return ((CGFloat(line) * lineHeight + fixedBaseline) * 2).rounded() / 2 }
        let before = line == 0 ? 0 : CGFloat(line) * lineHeight + CGFloat(line - 1) * spacing
        return floor(before + lineHeight - spacing * 2) + (line > 0 ? spacing : 0) + lift
    }
}

public struct LoomFirstLineIndent: Equatable {
    public let width: CGFloat
    private let right: CGFloat

    public init(_ points: CGFloat = 0, in room: CGFloat = .infinity, fromRight: Bool = false) {
        width = min(points, max(0, room - 1))
        right = fromRight ? width : 0
    }

    public var left: CGFloat { width - right }

    public func free(_ line: Int, _ width: CGFloat) -> CGFloat { line == 0 ? width - right : width }
}

public struct LoomTextFlow<Line: LoomFlowLine> {
    public private(set) var lines: [Line] = []
    public private(set) var origins: [CGPoint] = []
    public private(set) var widths: [CGFloat] = []
    public private(set) var truncated = false
    public private(set) var truncationSource: Line?
    public private(set) var start = 0
    private let grid: LoomLineGrid
    private let width: CGFloat
    private let indent: LoomFirstLineIndent
    private var widest: CGFloat = 0
    private var height: CGFloat = 0

    public init(grid: LoomLineGrid, width: CGFloat, indent: LoomFirstLineIndent = LoomFirstLineIndent()) {
        self.grid = grid
        self.width = width
        self.indent = indent
    }

    public var size: CGSize {
        CGSize(width: ceil(widest), height: lines.isEmpty ? grid.advance : height)
    }

    public mutating func reuse(_ known: ArraySlice<Line>, widths: [CGFloat], next: Int) {
        for line in known.indices { append(known[line], lineWidth: widths[line], isIndented: false) }
        start = next
    }

    public mutating func append(_ laid: [Line], truncated: Bool, source: Line?) {
        for line in laid { append(line, lineWidth: line.flowWidth, isIndented: lines.isEmpty) }
        if truncated { self.truncated = true }
        if let source { truncationSource = source }
    }

    public mutating func align(_ align: Align, natural: Bool = false) {
        origins = Self.aligned(lines, origins, width: size.width, indent: indent, align, natural: natural)
    }

    public static func aligned(_ lines: [Line], _ origins: [CGPoint], width: CGFloat, indent: LoomFirstLineIndent = LoomFirstLineIndent(), _ align: Align, natural: Bool) -> [CGPoint] {
        guard align != .start || natural else { return origins }
        return zip(lines, origins).enumerated().map { index, placed in
            let (line, origin) = placed
            guard !natural || line.flowsRightToLeft else { return origin }
            let free = indent.free(index, width - line.flowWidth - origin.x)
            return CGPoint(x: origin.x + (align == .center ? free / 2 : free), y: origin.y)
        }
    }

    private mutating func append(_ line: Line, lineWidth: CGFloat, isIndented: Bool) {
        widest = max(widest, min(width, min(width, lineWidth) + (isIndented ? indent.width : 0)))
        widths.append(lineWidth)
        origins.append(CGPoint(x: isIndented ? indent.left : 0, y: grid.baseline(lines.count)))
        lines.append(line)
        height += grid.advance
    }
}

extension LoomClusterLine: LoomFlowLine {
    public var flowWidth: CGFloat { metrics.inkWidth }
    public var flowsRightToLeft: Bool { containsRightToLeft }
}
