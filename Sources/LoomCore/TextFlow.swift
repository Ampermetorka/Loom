import Foundation

public protocol LoomFlowLine {
    var flowWidth: CGFloat { get }
    var flowsRightToLeft: Bool { get }
}

public struct LoomLineGrid: Equatable {
    public let lineHeight: CGFloat
    public let spacing: CGFloat
    package let lift: CGFloat
    package let fixedBaseline: CGFloat?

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
    public static func aligned(_ lines: [Line], _ origins: [CGPoint], width: CGFloat, indent: LoomFirstLineIndent = LoomFirstLineIndent(), _ align: Align, natural: Bool) -> [CGPoint] {
        guard align != .start || natural else { return origins }
        return zip(lines, origins).enumerated().map { index, placed in
            let (line, origin) = placed
            guard !natural || line.flowsRightToLeft else { return origin }
            let free = indent.free(index, width - line.flowWidth - origin.x)
            return CGPoint(x: origin.x + (align == .center ? free / 2 : free), y: origin.y)
        }
    }
}

extension LoomClusterLine: LoomFlowLine {
    public var flowWidth: CGFloat { metrics.inkWidth }
    public var flowsRightToLeft: Bool { containsRightToLeft }
}
