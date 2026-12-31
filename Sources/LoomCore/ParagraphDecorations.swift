import Foundation
import LoomGeometry

struct LoomParagraphDecorations {
    typealias Shape = LoomParagraphShape

    private var asked: [(kind: Shape.Decoration.Kind?, line: Int, index: Int, range: NSRange, height: CGFloat, color: LoomColor?)] = []
    private(set) var items: [Shape.Decoration] = []

    mutating func append(_ line: Shape.Line, at index: Int, start: Int, isTruncated: Bool,
                         paragraph: LoomParagraph, font: LoomFont) {
        if isTruncated, Self.takesColorFromContext(line.line, before: start) { return }
        paragraph.label.forEachDecorationRun(in: line.range) { range, run in
            let isEmbedded = appendEmbeddedItems(paragraph.embeddedRanges, in: range, at: index)
            let isDecorated = line.isLastAllowedLine || !Self.contains(range.location, in: paragraph.undecoratedRanges)
            guard isDecorated else { return }
            if !isEmbedded, run.strikethrough {
                asked.append((.strikethrough, index, 0, range, LoomTextBaseline.capHeight(run.font ?? font), run.color))
            }
            if run.underline || Self.contains(range.location, in: paragraph.underlineRanges) {
                asked.append((.underline, index, 0, range, line.frame.height, run.color))
            }
        }
    }

    mutating func place(in shape: Shape) -> [Shape.EmbeddedItem] {
        var embedded: [Shape.EmbeddedItem] = []
        for (ask, spot) in zip(asked, LoomShapedLine.spots(asked.map { (shape.lines[$0.line].line, $0.range, $0.kind == nil) })) {
            let line = shape.lines[ask.line]
            if let kind = ask.kind {
                if let frame = Self.ruleFrame(ask.range, height: ask.height, line: line, spot: spot) {
                    items.append(.init(kind: kind, line: ask.line, range: ask.range, color: ask.color, frame: frame))
                }
            } else if let found = Self.embeddedRect(for: ask.range, in: line.line, spot: spot) {
                let pen = floor(line.line.pen(flush: line.flush, width: shape.size.width))
                let rect = found.offsetBy(dx: line.frame.minX, dy: line.frame.minY).offsetBy(dx: pen, dy: 0)
                embedded.append(.init(index: ask.index, line: ask.line, range: ask.range, rect: Self.floored(rect, to: shape.options.embeddedPixelScale)))
            }
        }
        return embedded
    }

    private static func ruleFrame(_ range: NSRange, height: CGFloat, line: Shape.Line, spot: LoomShapedLine.Spot) -> CGRect? {
        let lower = floor(spot.start.primary)
        var upper = ceil(spot.end.primary)
        if line.isLastAllowedLine {
            if lower > 0, upper == 0, !runsLeft(range, from: lower, in: line.line) { upper = line.frame.width }
            if lower == 0, !NSLocationInRange(line.line.character(at: CGPoint(x: lower, y: line.frame.minY)), range) { return nil }
        }
        return CGRect(x: lower < upper ? lower : upper, y: 0, width: abs(upper - lower), height: height)
    }

    private mutating func appendEmbeddedItems(_ ranges: [NSRange], in range: NSRange, at lineIndex: Int) -> Bool {
        var index = ranges.prefixEnd { NSMaxRange($0) <= range.location }
        var found = false
        while index < ranges.count, ranges[index].location < NSMaxRange(range) {
            asked.append((nil, lineIndex, index, NSIntersectionRange(ranges[index], range), 0, nil))
            found = true
            index += 1
        }
        return found
    }

    private static func embeddedRect(for range: NSRange, in line: LoomShapedLine, spot: LoomShapedLine.Spot) -> CGRect? {
        let lineRange = line.characterRange
        let start = spot.start
        guard range.location >= lineRange.location, NSMaxRange(range) <= NSMaxRange(lineRange),
              lineRange.location == range.location || start.primary != 0 else { return nil }

        let extent = spot.ink
        let left = floor(extent.map { Double($0.minX) } ?? start.secondary)
        let right = ceil(extent.map { Double($0.maxX) } ?? spot.end.secondary)
        guard abs(right - left) < 200 else { return nil }
        var width = floor(abs(right - left))
        if Int(width) % 2 != 0 { width += 1 }
        let metrics = line.metrics
        let height = metrics.ascent + metrics.descent
        let rect = CGRect(x: min(left, right) + 1, y: floor(metrics.descent - height), width: width, height: ceil(height))
        return rect.insetBy(dx: -2, dy: -2)
    }

    private static func runsLeft(_ range: NSRange, from start: CGFloat, in line: LoomShapedLine) -> Bool {
        line.glyphExtent(of: range).map { $0.minX + $0.maxX < start * 2 } ?? false
    }

    private static func takesColorFromContext(_ line: LoomShapedLine, before start: Int) -> Bool {
        line.contextColorStart.map { $0 <= start } ?? false
    }

    private static func floored(_ rect: CGRect, to scale: CGFloat?) -> CGRect {
        guard let scale else { return rect }
        return CGRect(x: floor(rect.minX * scale) / scale, y: floor(rect.minY * scale) / scale,
                      width: floor(rect.width * scale) / scale, height: floor(rect.height * scale) / scale)
    }

    private static func contains(_ location: Int, in ranges: [NSRange]) -> Bool {
        let index = ranges.prefixEnd { NSMaxRange($0) <= location }
        return index < ranges.count && NSLocationInRange(location, ranges[index])
    }
}
