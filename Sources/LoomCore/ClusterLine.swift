import CLoomBridge
import Foundation
import LoomGeometry

public struct LoomGlyphCluster: Equatable {
    public let range: NSRange
    public let advance: CGFloat
    public let hasColor: Bool

    public init(range: NSRange, advance: CGFloat, hasColor: Bool = false) {
        self.range = range
        self.advance = advance
        self.hasColor = hasColor
    }
}

public typealias LoomReadingPart = LoomBidiPart

extension LoomBidiPart: @retroactive Equatable {
    public static func == (lhs: Self, rhs: Self) -> Bool {
        (lhs.end, lhs.level, lhs.paragraph) == (rhs.end, rhs.level, rhs.paragraph)
    }
}

public protocol LoomTextShaper: AnyObject {
    func clusters(of text: String, style: LoomClusterStyle) -> [LoomGlyphCluster]
    func lineBreaks(in text: String) -> [Int]?
    func readingParts(of text: String) -> [LoomReadingPart]
    func mask(of text: String, font: LoomFont, scale: CGFloat, x: CGFloat) -> LoomTextMask?
    func face(of font: LoomFont) -> LoomShapedFace?
}

public struct LoomShapedFace {
    public let family: String
    public let size: Double
    public let weight: Double
    public let flags: UInt32
    public let features: String

    public init(family: String, size: Double, weight: Double, flags: UInt32, features: String) {
        (self.family, self.size, self.weight, self.flags, self.features) = (family, size, weight, flags, features)
    }
}

public struct LoomTextMask {
    public let x: Int
    public let y: Int
    public let width: Int
    public let height: Int
    public let bytes: [UInt8]

    public init(x: Int, y: Int, width: Int, height: Int, bytes: [UInt8]) {
        (self.x, self.y, self.width, self.height, self.bytes) = (x, y, width, height, bytes)
    }
}

extension LoomTextShaper {
    public func lineBreaks(in text: String) -> [Int]? { nil }
    public func readingParts(of text: String) -> [LoomReadingPart] { LoomEstimatedTextShaper.readingParts(of: text) }
    public func mask(of text: String, font: LoomFont, scale: CGFloat, x: CGFloat) -> LoomTextMask? { nil }
    public func face(of font: LoomFont) -> LoomShapedFace? { nil }
}

public struct LoomClusterStyle {
    public var font: LoomFont
    public var color: LoomColor?
    public var kern: CGFloat
    public var strikethrough: Bool
    public var underline: Bool
    public var face = 0
    package var isToken = false
    public var attachment: CGFloat?
    public var gap: CGFloat = 0

    public init(font: LoomFont, color: LoomColor? = nil, kern: CGFloat = 0, strikethrough: Bool = false, underline: Bool = false) {
        self.font = font
        self.color = color
        self.kern = kern
        self.strikethrough = strikethrough
        self.underline = underline
    }

    func shapes(like other: Self) -> Bool {
        font === other.font && kern == other.kern && face == other.face && attachment == nil && other.attachment == nil
    }

    func spaces(like other: Self) -> Bool {
        font === other.font && kern == other.kern && face == other.face && attachment == other.attachment && gap == other.gap
    }
}

extension LoomShapedCluster {
    var range: NSRange { NSRange(location: location, length: length) }
    var advance: CGFloat { CGFloat(distance) }

    func moved(by delta: Int) -> Self {
        var result = self
        result.location += delta
        return result
    }
}

public final class LoomClusterLine: LoomLineGeometry {
    typealias Cluster = LoomShapedCluster

    public struct Glyphs {
        public let range: NSRange
        public let x: CGFloat
        public let advance: CGFloat
        public let isRightToLeft: Bool
        public let isToken: Bool
        public let hasColor: Bool
        public let style: LoomClusterStyle

        func moved(by delta: Int) -> Self {
            Self(range: NSRange(location: range.location + delta, length: range.length), x: x, advance: advance, isRightToLeft: isRightToLeft, isToken: isToken, hasColor: hasColor, style: style)
        }
    }

    public let characterRange: NSRange
    public let metrics: LoomLineMetrics
    public let glyphs: [Glyphs]
    public let cut: Range<Int>?
    public let containsRightToLeft: Bool
    public let startsRightToLeft: Bool
    let clusters: [Cluster]
    private let styles: [LoomClusterStyle]
    private let placed: [LoomPlacedGlyph]
    private let logical: Int
    let levels: [Int]
    let readsRightToLeft: Bool

    struct Measure {
        let metrics: LoomLineMetrics
        let containsRightToLeft: Bool
        let startsRightToLeft: Bool
        let readsRightToLeft: Bool
        let levels: [Int]
        let moved: [Cluster]
        let placed: [LoomPlacedGlyph]
        let logical: Int
        let indices: Range<Int>
        let splitsRun: Bool

        @inline(__always)
        init(_ clusters: [Cluster], at range: NSRange, styles: [LoomClusterStyle], readings: [LoomReadingPart], draws: Bool, tabs: Bool) {
            let room = min(range.length, clusters.count)
            var levels = [Int](repeating: 0, count: readings.isEmpty ? 0 : room)
            var moved = tabs ? Array(clusters.prefix(room)) : []
            var placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: draws ? room : 0)
            let found = loom_label_line(clusters, clusters.count, nil, 0, readings, readings.count, NSMaxRange(range), LoomLineQuestion(start: range.location, width: 0, count: range.length, covered: 0, limit: 0, wraps: false, exact: true, reshaped: false),
                                        &levels, levels.count, &moved, moved.count, &placed, placed.count)
            LoomClusterLine.trim(&levels, to: found.count)
            LoomClusterLine.trim(&moved, to: found.count)
            LoomClusterLine.trim(&placed, to: found.count)
            let indices = found.first..<found.first + found.count
            self.init(found.line, clusters[indices], styles: styles, levels: levels, moved: moved, placed: placed, splitsRun: found.reshape)
        }

        @inline(__always)
        init(_ laid: LoomLabelMetrics, _ clusters: ArraySlice<Cluster>, styles: [LoomClusterStyle], levels: [Int], moved: [Cluster] = [],
             placed: [LoomPlacedGlyph], splitsRun: Bool = false) {
            (indices, self.splitsRun) = (clusters.indices, splitsRun)
            var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
            var style = -1
            for cluster in clusters where cluster.style != style {
                let font = styles[cluster.style].font, isFirst = style < 0
                ascent = isFirst ? font.ascender : max(ascent, font.ascender)
                descent = isFirst ? -font.descender : max(descent, -font.descender)
                leading = isFirst ? font.leading : max(leading, font.leading)
                style = cluster.style
            }
            self.levels = laid.ordered ? levels : []
            self.placed = laid.kept < 0 ? [] : placed
            (self.moved, logical) = (moved, laid.kept)
            containsRightToLeft = laid.containsRTL
            startsRightToLeft = laid.startsRTL
            readsRightToLeft = laid.readsRTL
            metrics = LoomLineMetrics(width: CGFloat(laid.width), trailingWhitespace: CGFloat(laid.trailing),
                                      ascent: ascent, descent: descent, leading: leading)
        }
    }

    fileprivate init(_ measure: Measure, clusters: [Cluster], styles: [LoomClusterStyle], range: NSRange, cut: Range<Int>?) {
        self.clusters = clusters
        self.styles = styles
        self.cut = cut
        characterRange = range
        metrics = measure.metrics
        containsRightToLeft = measure.containsRightToLeft
        startsRightToLeft = measure.startsRightToLeft
        readsRightToLeft = measure.readsRightToLeft
        (placed, logical, levels) = (measure.placed, measure.logical, measure.levels)
        glyphs = placed.map {
            Glyphs(range: NSRange(location: $0.location, length: $0.length), x: $0.x, advance: $0.advance, isRightToLeft: $0.isRightToLeft,
                   isToken: $0.isToken, hasColor: $0.hasColor, style: styles[$0.style])
        }
    }

    private init(_ line: LoomClusterLine, movedBy delta: Int) {
        characterRange = NSRange(location: line.characterRange.location + delta, length: line.characterRange.length)
        (metrics, cut, styles, logical, levels, readsRightToLeft) = (line.metrics, line.cut, line.styles, line.logical, line.levels, line.readsRightToLeft)
        (containsRightToLeft, startsRightToLeft) = (line.containsRightToLeft, line.startsRightToLeft)
        glyphs = line.glyphs.map { $0.moved(by: delta) }
        placed = line.placed.map { LoomPlacedGlyph(location: $0.location + delta, length: $0.length, style: $0.style, logical: $0.logical, x: $0.x, advance: $0.advance,
                                                   isRightToLeft: $0.isRightToLeft, isToken: $0.isToken, hasColor: $0.hasColor) }
        clusters = line.clusters.map { $0.moved(by: delta) }
    }

    public func moved(by delta: Int) -> LoomClusterLine { delta == 0 ? self : LoomClusterLine(self, movedBy: delta) }

    public var typographicBounds: LoomLineMetrics { metrics }
    public var mixesDirections: Bool { containsRightToLeft && glyphs.contains { !$0.isRightToLeft } }
    public var runsLeftToRight: Bool { !containsRightToLeft }
    public var glyphCount: Int { glyphs.count }

    public var directionRuns: [LoomLineRun] {
        var runs = [LoomLabelRun](repeating: LoomLabelRun(), count: placed.count)
        let count = loom_label_runs(placed, placed.count, &runs)
        return runs.prefix(max(0, count)).map {
            LoomLineRun(range: NSRange(location: $0.location, length: $0.length), extent: LoomLineExtent(minX: $0.min, maxX: $0.max),
                        isRightToLeft: $0.isRightToLeft, isToken: $0.isToken)
        }
    }

    public var contextColorStart: Int? { glyphs.first { $0.style.color == nil }?.range.location }

    public func caret(at index: Int) -> LoomLineCaret {
        let caret = loom_label_caret(placed, placed.count, max(0, logical), characterRange.location, characterRange.length, index)
        return LoomLineCaret(primary: caret.primary, secondary: caret.secondary)
    }

    public func character(at point: CGPoint) -> Int {
        loom_label_character(placed, placed.count, Double(point.x), characterRange.location).character
    }

    package func glyphIndex(at x: CGFloat) -> Int? {
        let hit = loom_label_character(placed, placed.count, Double(x), characterRange.location)
        return hit.found ? hit.location : nil
    }

    public func pen(flush: CGFloat, width: CGFloat) -> CGFloat {
        max(0, (width - metrics.inkWidth) * flush)
    }

    public func glyphExtent(of range: NSRange) -> LoomLineExtent? {
        let extent = loom_label_extent(placed, placed.count, range.location, range.length)
        return extent.found ? LoomLineExtent(minX: extent.min, maxX: extent.max) : nil
    }

    public func glyphExtents(of ranges: [NSRange]) -> [LoomLineExtent?] { ranges.map { glyphExtent(of: $0) } }

    public func clusters(in text: NSString) -> [LoomLineCluster] {
        glyphs.filter { !$0.isToken }.map { LoomLineCluster(location: $0.range.location, extent: LoomLineExtent(minX: $0.x, maxX: $0.x + $0.advance)) }
    }

    func fitted(in width: CGFloat, reserve: CGFloat = 0, truncation: LoomTextTruncation, measuring: Bool = false, token: () -> LoomClusterLine,
                unfitted: (LoomClusterLine) -> LoomClusterLine?) -> LoomClusterLine? {
        guard metrics.inkWidth > width else { return self }
        let mark = token(), room = width - reserve
        return mark.metrics.width > room ? unfitted(mark) : cut(to: room, truncation: truncation, mark: mark, measuring: measuring)
    }

    func truncated(maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        let line = fitted(in: maxWidth, reserve: reserve, truncation: truncation, token: token) { cut(to: maxWidth - reserve, truncation: truncation, mark: $0) } ?? self
        return (line, line !== self)
    }

    public func truncated(to width: CGFloat, token: LoomClusterLine) -> LoomClusterLine? { fitted(in: width, truncation: .end, token: { token }) { _ in nil } }

    private static func trim<Element>(_ values: inout [Element], to count: Int) {
        if values.count - count > 64 { values = Array(values.prefix(count)) } else { values.removeLast(max(0, values.count - count)) }
    }

    func cut(to width: CGFloat, truncation: LoomTextTruncation, mark: LoomClusterLine, measuring: Bool = false) -> LoomClusterLine {
        let capacity = clusters.count + mark.clusters.count
        var kept = clusters + mark.clusters
        var order = [Int](repeating: 0, count: levels.isEmpty ? 0 : capacity)
        var placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: measuring ? 0 : capacity)
        let clip = loom_label_clip(clusters, clusters.count, levels, levels.count, mark.clusters, mark.clusters.count, styles.count,
                                   Double(width - mark.metrics.width), truncation.rawValue, readsRightToLeft,
                                   characterRange.location, characterRange.length, &kept, &order, capacity, &placed, placed.count)
        let styles = styles + mark.styles
        Self.trim(&kept, to: clip.count)
        Self.trim(&order, to: clip.count)
        Self.trim(&placed, to: clip.count)
        let measure = Measure(clip.line, kept[...], styles: styles, levels: order, placed: placed)
        return LoomClusterLine(measure, clusters: kept, styles: styles, range: characterRange, cut: clip.start..<clip.end)
    }
}

public struct LoomClusterBreaker {
    private let clusters: [LoomClusterLine.Cluster]
    private let text: LoomClusterText
    let source: NSString
    private let parts: [LoomReadingPart]
    private let containsTabs: Bool
    private var measuring = false
    public let length: Int
    public let unchangedBreakLength: Int

    public struct Measurer: LoomFlowBreaking {
        public struct Line: LoomFlowLine {
            public let characterRange: NSRange
            public let metrics: LoomLineMetrics
            public let cut: Range<Int>?
            public let flowsRightToLeft: Bool
            public let startsRightToLeft: Bool
            public var flowWidth: CGFloat { metrics.inkWidth }

            fileprivate init(_ line: LoomClusterLine) {
                characterRange = line.characterRange
                metrics = line.metrics
                cut = line.cut
                flowsRightToLeft = line.containsRightToLeft
                startsRightToLeft = line.startsRightToLeft
            }

            fileprivate init(_ measure: LoomClusterLine.Measure, range: NSRange) {
                characterRange = range
                metrics = measure.metrics
                cut = nil
                flowsRightToLeft = measure.containsRightToLeft
                startsRightToLeft = measure.startsRightToLeft
            }
        }

        private let breaker: LoomClusterBreaker

        public init(_ source: LoomClusterBreaker) {
            var copy = source
            copy.measuring = true
            breaker = copy
        }

        public var length: Int { breaker.length }
        public var unchangedBreakLength: Int { breaker.unchangedBreakLength }

        public func suggestedCount(at start: Int, width: CGFloat) -> Int {
            breaker.suggestedCount(at: start, width: width)
        }

        public func count(at start: Int, width: CGFloat) -> Int {
            breaker.count(at: start, width: width)
        }

        public func line(at start: Int, count: Int) -> Line {
            breaker.measure(at: start, count: count)
        }

        public func rest(at start: Int) -> Line {
            breaker.measure(at: start, count: length - start)
        }

        public func lastLine(at start: Int, count: Int, width: CGFloat, truncation: LoomTextTruncation,
                             token: () -> LoomClusterLine) -> (line: Line, source: Line, isCut: Bool) {
            let result = breaker.lastLine(at: start, count: count, width: width, truncation: truncation, token: token)
            return (Line(result.line), Line(result.source), result.line !== result.source)
        }
    }

    fileprivate struct Part {
        let clusters: [LoomClusterLine.Cluster]
        let range: NSRange
        let measure: LoomClusterLine.Measure
    }

    fileprivate init(_ text: LoomClusterText, lineBreaks: [Int]?, parts: [LoomReadingPart], earlier: LoomClusterBreaker?) {
        self.text = text
        let source = text.string as NSString
        self.source = source
        length = source.length
        let start = lineBreaks == nil ? 0 : earlier.map { text.unchangedLength(since: $0.text) } ?? 0
        let units = Array(start == 0 ? text.string.utf16 : source.substring(from: start).utf16)
        var clusters = text.clusters(in: NSRange(location: start, length: source.length - start), source: source, units: units)
        let added = clusters.count
        var held = 0
        if start > 0, let earlier {
            held = earlier.clusters.count
            clusters = earlier.clusters + clusters
        }
        let fallback: [LoomBreakScalar] = lineBreaks == nil ? clusters.map { cluster in
            let scalar = Self.scalar(in: units, at: NSMaxRange(cluster.range) - 1)
            let category = Unicode.Scalar(scalar)?.properties.generalCategory
            return LoomBreakScalar(value: scalar, opens: category == .openPunctuation || category == .initialPunctuation,
                                   closes: category == .closePunctuation || category == .finalPunctuation)
        } : []
        let count = clusters.count
        let before = earlier?.parts ?? []
        let plan = loom_cluster_prepare(&clusters, count, held, units, units.count, start,
                                        lineBreaks ?? [], lineBreaks?.count ?? 0, fallback, fallback.count,
                                        parts, parts.count, before, before.count)
        clusters.removeLast(count - plan.count)
        let kept = plan.count - added
        if kept > 0, added > 0 { clusters[kept - 1].joins = text.shapesAlike(clusters[kept - 1].style, clusters[kept].style) }
        self.clusters = clusters
        self.parts = parts
        containsTabs = plan.tabs
        unchangedBreakLength = plan.unchanged
    }

    public var drawnWidth: CGFloat {
        var widest: CGFloat = 0, start = 0
        for index in clusters.indices where clusters[index].isHardBreak || index == clusters.count - 1 {
            let range = clusters[index].range, end = clusters[index].isHardBreak ? range.location : NSMaxRange(range)
            if end > start { widest = max(widest, measure(at: start, count: end - start).metrics.width) }
            start = NSMaxRange(range)
        }
        return widest
    }

    public func suggestedCount(at start: Int, width: CGFloat) -> Int {
        breakLine(at: start, width: width, wraps: true).length
    }

    public func clusterEnd(at start: Int, width: CGFloat) -> Int {
        start + max(0, breakLine(at: start, width: width, wraps: false).length - 1)
    }

    private func breakLine(at start: Int, width: CGFloat, wraps: Bool) -> LoomLabelLine {
        var question = LoomLineQuestion(start: start, width: width, count: 0, covered: 0, limit: 0, wraps: wraps, exact: false, reshaped: false)
        var shaped: [LoomClusterLine.Cluster] = []
        while true {
            let found = loom_label_line(clusters, clusters.count, shaped, shaped.count, parts, parts.count, length, question, nil, 0, nil, 0, nil, 0)
            guard found.reshape else { return found }
            shaped = text.clusters(in: NSRange(location: start, length: found.length), source: source)
            (question.reshaped, question.covered, question.limit) = (true, found.length, found.end)
        }
    }

    public func widths(keeping lines: [NSRange], at width: CGFloat) -> Range<CGFloat>? {
        var lower = Double.leastNonzeroMagnitude, upper = Double.infinity
        for line in lines {
            let question = LoomLineQuestion(start: line.location, width: width == 0 ? .leastNonzeroMagnitude : width, count: line.length, covered: 0, limit: 0, wraps: false, exact: true, reshaped: false)
            let kept = loom_label_line(clusters, clusters.count, nil, 0, parts, parts.count, length, question, nil, 0, nil, 0, nil, 0).keeps
            (lower, upper) = (max(lower, kept.lower), min(upper, kept.upper))
        }
        return lower < upper ? CGFloat(lower)..<CGFloat(upper) : nil
    }

    public func size(_ size: CGFloat, width: CGFloat, keeping lines: [(range: NSRange, inset: CGFloat, room: CGFloat?)]) -> CGFloat {
        let widest = containsTabs || width >= .greatestFiniteMagnitude ? size : width
        var size = size
        while let line = lines.first(where: { ($0.room ?? widest) > size && suggestedCount(at: $0.range.location, width: size - $0.inset) != $0.range.length }) { size = line.room ?? widest }
        return size
    }

    public func line(at start: Int, count: Int, offset: Double? = nil) -> LoomClusterLine {
        let part = part(at: start, count: count, draws: !measuring)
        let indices = part.measure.indices
        let measured = containsTabs ? part.measure.moved : indices.count == part.clusters.count ? part.clusters : Array(part.clusters[indices])
        return LoomClusterLine(part.measure, clusters: measured, styles: text.styles, range: part.range, cut: nil)
    }

    fileprivate func measure(at start: Int, count: Int) -> Measurer.Line {
        let part = part(at: start, count: count, draws: false)
        return Measurer.Line(part.measure, range: part.range)
    }

    @inline(__always)
    private func part(at start: Int, count: Int, draws: Bool) -> Part {
        let range = NSRange(location: start, length: max(0, min(count, length - start)))
        var storage = clusters
        var measure = LoomClusterLine.Measure(storage, at: range, styles: text.styles, readings: parts, draws: draws, tabs: containsTabs)
        if measure.splitsRun {
            storage = text.clusters(in: range, source: source)
            measure = LoomClusterLine.Measure(storage, at: range, styles: text.styles, readings: parts, draws: draws, tabs: containsTabs)
        }
        return Part(clusters: storage, range: range, measure: measure)
    }

    public func rest(at start: Int, offset: Double? = nil) -> LoomClusterLine {
        line(at: start, count: length - start, offset: offset)
    }

    public func lastLine(at start: Int, count: Int, width: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, source: LoomClusterLine) {
        let source = rest(at: start)
        let fit = breakLine(at: start, width: .infinity, wraps: true), end = fit.first + fit.count
        if truncation == .end, fit.count > 0, clusters[end - 1].isHardBreak, NSMaxRange(clusters[end - 1].range) < length {
            let paragraph = line(at: start, count: clusters[end - 1].range.location - start), mark = token()
            return (paragraph.cut(to: min(width, ceil(paragraph.metrics.width + mark.metrics.width)), truncation: .end, mark: mark, measuring: measuring), source)
        }
        return (source.fitted(in: width, truncation: truncation, measuring: measuring, token: token) { _ in line(at: start, count: count) } ?? source, source)
    }

    private static func scalar(in units: [UInt16], at index: Int) -> UInt32 {
        let unit = UInt32(units[index])
        guard unit & 0xFC00 == 0xDC00, index > 0 else { return unit }
        let lead = UInt32(units[index - 1])
        return lead & 0xFC00 == 0xD800 ? 0x10000 + (lead & 0x3FF) << 10 + unit & 0x3FF : unit
    }
}

public struct LoomClusterText {
    public struct Run {
        public let text: String
        public let style: LoomClusterStyle

        public init(_ text: String, style: LoomClusterStyle) {
            self.text = text
            self.style = style
        }
    }

    public let string: String
    public let length: Int
    fileprivate let styles: [LoomClusterStyle]
    private let runs: [(range: NSRange, text: String)]
    private let shaper: LoomTextShaper

    public init(_ runs: [Run], shaper: LoomTextShaper) {
        self.shaper = shaper
        string = runs.count == 1 ? runs[0].text : runs.map(\.text).joined()
        let runs = runs.filter { !$0.text.isEmpty }
        var location = 0
        self.runs = runs.map { run in
            let range = NSRange(location: location, length: run.text.utf16.count)
            location += range.length
            return (range, run.text)
        }
        styles = runs.map(\.style)
        length = location
    }

    public var firstFont: LoomFont? { styles.first?.font }

    public func breaker(growing earlier: LoomClusterBreaker? = nil) -> LoomClusterBreaker {
        LoomClusterBreaker(self, lineBreaks: shaper.lineBreaks(in: string), parts: shaper.readingParts(of: string), earlier: earlier)
    }

    fileprivate func unchangedLength(since earlier: LoomClusterText) -> Int {
        guard shaper === earlier.shaper else { return 0 }
        var same = 0
        while same < min(runs.count, earlier.runs.count), styles[same].spaces(like: earlier.styles[same]),
              runs[same].text.utf8.elementsEqual(earlier.runs[same].text.utf8) { same += 1 }
        while same > 0, joinsPrevious(same) || earlier.joinsPrevious(same) { same -= 1 }
        return same == 0 ? 0 : NSMaxRange(runs[same - 1].range)
    }

    private func joinsPrevious(_ run: Int) -> Bool {
        run < runs.count && styles[run].shapes(like: styles[run - 1])
    }

    fileprivate func shapesAlike(_ first: Int, _ second: Int) -> Bool {
        first == second ? styles[first].attachment == nil : styles[first].shapes(like: styles[second])
    }

    private func text(of runs: ClosedRange<Int>, in range: NSRange, source: NSString) -> String {
        guard range.location == self.runs[runs.lowerBound].range.location, NSMaxRange(range) == NSMaxRange(self.runs[runs.upperBound].range) else {
            return source.substring(with: range)
        }
        return runs.count == 1 ? self.runs[runs.lowerBound].text : self.runs[runs].map(\.text).joined()
    }

    fileprivate func clusters(in selection: NSRange, source: NSString, units supplied: [UInt16]? = nil) -> [LoomClusterLine.Cluster] {
        let selected = selection.length == length ? string : source.substring(with: selection)
        let units = supplied ?? Array(selected.utf16)
        var clusters: [LoomClusterLine.Cluster] = []
        clusters.reserveCapacity(selection.length)
        func append(_ range: NSRange, advance: CGFloat, hasColor: Bool = false, style: Int) {
            let start = range.location - selection.location
            if let last = clusters.indices.last { clusters[last].joins = shapesAlike(clusters[last].style, style) }
            clusters.append(.init(location: range.location, length: range.length, style: style, distance: Double(advance),
                                  isWhitespace: units[start..<(start + range.length)].allSatisfy(Self.isWhitespace),
                                  isTab: range.length == 1 && units[start] == 0x09, isToken: styles[style].isToken, hasColor: hasColor,
                                  isHardBreak: false, blank: false, allowed: false, joins: false))
        }
        var first = selection.location == 0 ? 0 : runs.prefixEnd { NSMaxRange($0.range) <= selection.location }
        while first < runs.count, runs[first].range.location < NSMaxRange(selection) {
            let style = styles[first]
            var last = first
            if let width = style.attachment {
                append(NSIntersectionRange(selection, runs[first].range), advance: width + style.gap, style: first)
                first += 1
                continue
            }
            while last + 1 < runs.count, runs[last + 1].range.location < NSMaxRange(selection), styles[last + 1].shapes(like: style) { last += 1 }
            let range = NSIntersectionRange(selection, NSUnionRange(runs[first].range, runs[last].range))
            var end = NSMaxRange(runs[first].range), gap = style.gap
            for cluster in shaper.clusters(of: range == selection ? selected : text(of: first...last, in: range, source: source), style: style) {
                let location = range.location + cluster.range.location
                while first < last, end <= location {
                    first += 1
                    (end, gap) = (NSMaxRange(runs[first].range), styles[first].gap)
                }
                let advance = units[location - selection.location] == 0x09 ? 0 : cluster.advance
                append(NSRange(location: location, length: cluster.range.length), advance: advance + (location + cluster.range.length >= end ? gap : 0),
                       hasColor: cluster.hasColor, style: first)
            }
            first = last + 1
        }
        return clusters
    }

    static func isWhitespace(_ unit: UInt16) -> Bool {
        unit < 0x1680 ? unit == 0x20 || (0x09...0x0D).contains(unit) || unit == 0x85 || unit == 0xA0 : Unicode.Scalar(unit)?.properties.isWhitespace == true
    }

    public func mark(_ text: String, font: LoomFont, color: LoomColor) -> LoomClusterLine {
        LoomClusterText([Run(text, style: LoomClusterStyle(font: font, color: color))], shaper: shaper).breaker().rest(at: 0)
    }

    func mark(_ text: String, style: LoomClusterStyle) -> LoomClusterLine {
        LoomClusterText([Run(text, style: style)], shaper: shaper).breaker().rest(at: 0)
    }

    public func style(at location: Int, effectiveRange: inout NSRange) -> LoomClusterStyle? {
        guard let run = runs.firstIndex(where: { NSLocationInRange(location, $0.range) }) else { return nil }
        effectiveRange = runs[run].range
        return styles[run]
    }

    public func forEachStyle(in range: NSRange, _ body: (NSRange, LoomClusterStyle) -> Void) {
        for (run, style) in zip(runs, styles) {
            let part = NSIntersectionRange(run.range, range)
            if part.length > 0 { body(part, style) }
        }
    }
}

#if !(canImport(AppKit) && canImport(CoreText))
public typealias LoomShapedLine = LoomClusterLine
public typealias LoomLineTruncation = LoomTextTruncation

extension LoomClusterBreaker: LoomLineBreaking {
    public func truncated(_ line: LoomClusterLine, maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation,
                          token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        line.truncated(maxWidth: maxWidth, reserve: reserve, truncation: truncation, token: token)
    }
}

extension LoomClusterText: LoomParagraphText {
    public func lineBreaker(offset: Double) -> LoomLineBreaking { breaker() }
    public func ellipsis(font: LoomFont, color: LoomColor) -> LoomClusterLine { mark("…", font: font, color: color) }

    public func foregroundColor(at location: Int, effectiveRange: inout NSRange) -> LoomColor? {
        style(at: location, effectiveRange: &effectiveRange)?.color
    }

    public func forEachDecorationRun(in range: NSRange, _ body: (NSRange, LoomDecorationRun) -> Void) {
        forEachStyle(in: range) { range, style in
            body(range, LoomDecorationRun(font: style.font, color: style.color, strikethrough: style.strikethrough, underline: style.underline))
        }
    }
}
#endif
