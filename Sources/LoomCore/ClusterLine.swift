import CLoomBridge
import Foundation
import LoomBridge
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

public final class LoomClusterLine: LoomLineGeometry {
    public struct Glyphs {
        public fileprivate(set) var range: NSRange
        public let x: CGFloat
        public let advance: CGFloat
        public let isRightToLeft: Bool
        public let isToken: Bool
        public let hasColor: Bool
        public let style: LoomClusterStyle
    }

    public let characterRange: NSRange
    public let metrics: LoomLineMetrics
    public private(set) var glyphs: [Glyphs]
    public let cut: Range<Int>?
    public let containsRightToLeft: Bool
    public let startsRightToLeft: Bool
    private let row: LoomLabelRow
    private let directions: [LoomLabelRun]
    private let logical: [Int]
    fileprivate let styles: [LoomClusterStyle]
    fileprivate let breaker: LoomClusterBreaker
    fileprivate let shift: Int

    fileprivate init(_ row: LoomLabelRow, placed: [LoomPlacedGlyph], runs: [LoomLabelRun], styles: [LoomClusterStyle], breaker: LoomClusterBreaker,
                     shift: Int = 0, logical: [Int]? = nil) {
        (self.row, directions, self.styles, self.breaker, self.shift) = (row, runs, styles, breaker, shift)
        self.logical = logical ?? (row.logical > 0 ? placed.prefix(row.logical).map(\.logical) : [])
        characterRange = NSRange(location: row.location, length: row.length)
        metrics = row.metrics
        cut = row.cut
        containsRightToLeft = row.containsRTL
        startsRightToLeft = row.startsRTL
        glyphs = placed.map {
            Glyphs(range: NSRange(location: $0.location, length: $0.length), x: $0.x, advance: $0.advance, isRightToLeft: $0.isRightToLeft,
                   isToken: $0.isToken, hasColor: $0.hasColor, style: styles[$0.style])
        }
    }

    public func moved(by delta: Int) -> LoomClusterLine {
        guard delta != 0 else { return self }
        var row = row, runs = directions
        row.location += delta
        for index in runs.indices { runs[index].location += delta }
        let line = LoomClusterLine(row, placed: [], runs: runs, styles: styles, breaker: breaker, shift: shift + delta, logical: logical)
        line.glyphs = glyphs
        for index in line.glyphs.indices { line.glyphs[index].range.location += delta }
        return line
    }

    public var typographicBounds: LoomLineMetrics { metrics }
    public var mixesDirections: Bool { containsRightToLeft && glyphs.contains { !$0.isRightToLeft } }
    public var glyphCount: Int { glyphs.count }

    public var directionRuns: [LoomLineRun] {
        directions.map {
            LoomLineRun(range: NSRange(location: $0.location, length: $0.length), extent: LoomLineExtent(minX: $0.min, maxX: $0.max),
                        isRightToLeft: $0.isRightToLeft, isToken: $0.isToken)
        }
    }

    public var contextColorStart: Int? { glyphs.first { $0.style.color == nil }?.range.location }

    private func spot(_ range: NSRange, ink: Bool) -> Spot {
        let from = caret(at: range.location)
        let to = range.length == 0 ? from : caret(at: NSMaxRange(range))
        let found = ink ? glyphExtent(of: range) : nil
        return LoomLabelSpot(from: LoomLabelCaret(primary: Double(from.primary), secondary: Double(from.secondary)),
                             to: LoomLabelCaret(primary: Double(to.primary), secondary: Double(to.secondary)),
                             extent: LoomLabelExtent(min: Double(found?.minX ?? 0), max: Double(found?.maxX ?? 0), found: found != nil))
    }

    public func caret(at index: Int) -> LoomLineCaret {
        func glyph(_ i: Int) -> Glyphs? {
            guard i >= 0, i < logical.count else { return nil }
            let visual = logical[i]
            return visual >= 0 && visual < glyphs.count ? glyphs[visual] : nil
        }
        func leading(_ g: Glyphs) -> CGFloat { g.isRightToLeft ? g.x + g.advance : g.x }
        func trailing(_ g: Glyphs) -> CGFloat { g.isRightToLeft ? g.x : g.x + g.advance }
        guard let first = glyph(0), let last = glyph(logical.count - 1) else { return LoomLineCaret(primary: 0, secondary: 0) }
        let location = characterRange.location
        if index <= location {
            let edge = first.range.location == location ? leading(first) : 0
            return LoomLineCaret(primary: edge, secondary: edge)
        }
        let end = location + characterRange.length
        let lastEnd = NSMaxRange(last.range)
        if index >= lastEnd {
            let edge = index == lastEnd || (index >= end && lastEnd == end) ? trailing(last) : 0
            return LoomLineCaret(primary: edge, secondary: edge)
        }
        var low = 0, high = logical.count
        while low < high {
            let middle = low + (high - low) / 2
            if let g = glyph(middle), NSMaxRange(g.range) <= index { low = middle + 1 } else { high = middle }
        }
        guard let current = glyph(low), current.range.location <= index else { return LoomLineCaret(primary: 0, secondary: 0) }
        let before = current.range.location == index ? glyph(low - 1) : nil
        let lead = leading(current)
        return LoomLineCaret(primary: lead, secondary: before.map(trailing) ?? lead)
    }

    public func character(at point: CGPoint) -> Int { hit(at: point.x).character }

    package func glyphIndex(at x: CGFloat) -> Int? { hit(at: x).glyph }

    package func hit(at x: CGFloat) -> (character: Int, glyph: Int?) {
        var after: Glyphs?
        var lastVisible: Glyphs?
        for glyph in glyphs where !glyph.isToken {
            lastVisible = glyph
            if after == nil, x < glyph.x + glyph.advance { after = glyph }
        }
        guard let nearest = after ?? lastVisible else { return (characterRange.location, nil) }
        let character = (x >= nearest.x + nearest.advance / 2) != nearest.isRightToLeft ? NSMaxRange(nearest.range) : nearest.range.location
        let under = after.flatMap { first in
            x >= first.x ? first : glyphs.first { !$0.isToken && x >= $0.x && x < $0.x + $0.advance }
        }
        return (character, under?.range.location)
    }

    public func pen(flush: CGFloat, width: CGFloat) -> CGFloat {
        max(0, (width - metrics.inkWidth) * flush)
    }

    public func glyphExtent(of range: NSRange) -> LoomLineExtent? {
        var found: LoomLineExtent?
        for glyph in glyphs where !glyph.isToken && NSLocationInRange(glyph.range.location, range) {
            let part = LoomLineExtent(minX: glyph.x, maxX: glyph.x + glyph.advance)
            found = found?.union(part) ?? part
        }
        return found
    }

    package static func spots(_ asks: [(line: LoomClusterLine, range: NSRange, ink: Bool)]) -> [Spot] {
        asks.map { $0.line.spot($0.range, ink: $0.ink) }
    }

    package static func inked(_ asks: [(line: LoomClusterLine, ranges: [NSRange])]) -> [Spot] {
        asks.flatMap { line, ranges in ranges.map { line.spot($0, ink: true) } }
    }

    func fitted(in width: CGFloat, reserve: CGFloat = 0, truncation: LoomTextTruncation, token: () -> LoomClusterLine,
                unfitted: (LoomClusterLine) -> LoomClusterLine?) -> LoomClusterLine? {
        guard metrics.inkWidth > width else { return self }
        let mark = token(), room = width - reserve
        return mark.metrics.width > room ? unfitted(mark) : cut(to: room, truncation: truncation, mark: mark)
    }

    func truncated(maxWidth: CGFloat, reserve: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, truncated: Bool) {
        let line = fitted(in: maxWidth, reserve: reserve, truncation: truncation, token: token) { cut(to: maxWidth - reserve, truncation: truncation, mark: $0) } ?? self
        return (line, line !== self)
    }

    public func truncated(to width: CGFloat, token: LoomClusterLine) -> LoomClusterLine? { fitted(in: width, truncation: .end, token: { token }) { _ in nil } }

    func cut(to width: CGFloat, truncation: LoomTextTruncation, mark: LoomClusterLine) -> LoomClusterLine {
        var ask = LoomLabelAsk()
        (ask.start, ask.length, ask.width, ask.truncation) = (characterRange.location - shift, characterRange.length, Double(width), truncation.rawValue)
        let laid = breaker.lay(ask, rows: 1, places: characterRange.length + mark.characterRange.length, initialMark: mark)
        return laid?.lines.first?.moved(by: shift) ?? self
    }
}

extension LoomClusterLine { package typealias Spot = LoomLabelSpot }

extension LoomLabelSpot {
    package var start: LoomLineCaret { LoomLineCaret(primary: from.primary, secondary: from.secondary) }
    package var end: LoomLineCaret { LoomLineCaret(primary: to.primary, secondary: to.secondary) }
    package var ink: LoomLineExtent? { extent.found ? LoomLineExtent(minX: extent.min, maxX: extent.max) : nil }
}

private extension LoomLabelRow {
    var metrics: LoomLineMetrics {
        LoomLineMetrics(width: CGFloat(width), trailingWhitespace: CGFloat(trailing), ascent: CGFloat(ascent), descent: CGFloat(descent), leading: CGFloat(leading))
    }

    var cut: Range<Int>? { isCut ? cutStart..<cutEnd : nil }
}

public struct LoomClusterBreaker {
    private final class Held {
        let object: LoomBridgeObject?
        let text: LoomClusterText
        let source: NSString
        let seam: Int

        init(_ object: LoomBridgeObject?, _ text: LoomClusterText, _ source: NSString, seam: Int) {
            (self.object, self.text, self.source, self.seam) = (object, text, source, seam)
        }
    }

    private let held: Held
    private var text: LoomClusterText { held.text }
    var source: NSString { held.source }
    private let containsTabs: Bool
    public let length: Int

    fileprivate init(_ text: LoomClusterText, lineBreaks: [Int]?, parts: [LoomReadingPart], earlier: LoomClusterBreaker?) {
        let source = text.string as NSString
        length = source.length
        let common = earlier.map { text.commonRuns(with: $0.text) } ?? 0
        let start = lineBreaks == nil ? 0 : earlier.map { text.unchangedLength(since: $0.text, common: common) } ?? 0
        let seam = earlier?.held.seam ?? 0
        let same = seam > 0 ? earlier.map { text.sameLength(as: $0.text, common: common) } ?? 0 : 0
        let first = seam > 8 && seam + 2 <= same ? min(start, seam - 8) : 0
        var units = [unichar](repeating: 0, count: length - first)
        source.getCharacters(&units, range: NSRange(location: first, length: units.count))
        let letters = text.letters(in: NSRange(location: start, length: source.length - start), source: source)
        let fallback: [LoomBreakScalar] = lineBreaks == nil ? letters.map { letter in
            let scalar = Self.scalar(in: units, at: letter.location + letter.length - 1)
            switch Unicode.Scalar(scalar)?.properties.generalCategory {
            case .openPunctuation?, .initialPunctuation?: return LoomBreakScalar(value: scalar, opens: true, closes: false)
            case .closePunctuation?, .finalPunctuation?: return LoomBreakScalar(value: scalar, opens: false, closes: true)
            default: return LoomBreakScalar(value: scalar, opens: false, closes: false)
            }
        } : []
        let spans = text.spans, looks = text.looks
        let opened = withExtendedLifetime(earlier?.held) {
            loom_label_open(earlier?.held.object?.id ?? 0, start, same, first, units, units.count, letters, letters.count, spans, spans.count, looks, looks.count,
                            lineBreaks ?? [], lineBreaks?.count ?? 0, fallback, fallback.count, parts, parts.count)
        }
        held = Held(try? LoomBridgeObject(LoomBridgeAnswer(id: opened.id, length: 1, state: LOOM_BRIDGE_DONE)), text, source, seam: opened.seam)
        containsTabs = opened.tabs
    }

    fileprivate func call<R>(_ body: (UInt64) -> R) -> R { held.object?.use(body) ?? body(0) }

    fileprivate var id: UInt64 { held.object?.id ?? 0 }

    private func paragraph(at start: Int) -> (contentsEnd: Int, end: Int) {
        let end = start + max(1, suggestedCount(at: start, width: .infinity))
        var contentsEnd = min(end, length)
        while contentsEnd > start, Unicode.Scalar(source.character(at: contentsEnd - 1)).map(CharacterSet.newlines.contains) == true { contentsEnd -= 1 }
        return (contentsEnd, end)
    }

    public func suggestedCount(at start: Int, width: CGFloat) -> Int {
        var ask = LoomLabelAsk()
        (ask.start, ask.length, ask.width) = (start, -1, Double(width))
        ask.stack = LoomLabelStack(limit: 1, mode: LoomTextLineMode.compact.rawValue, wraps: false)
        (ask.truncation, ask.cutsOnlyWhenTextRemains, ask.keepsWidestLine) = (4, true, true)
        return lay(ask, rows: 1, places: 0)?.rows.first?.length ?? 0
    }

    public func clusterEnd(at start: Int, width: CGFloat) -> Int {
        var ask = LoomLabelAsk()
        (ask.start, ask.length, ask.width) = (start, -1, Double(width))
        (ask.cutsOnlyWhenTextRemains, ask.breaksClusters) = (true, true)
        return start + max(0, (lay(ask, rows: 1, places: 0)?.rows.first?.length ?? 0) - 1)
    }

    public func line(at start: Int, count: Int, offset: Double? = nil) -> LoomClusterLine {
        var ask = LoomLabelAsk()
        (ask.start, ask.length) = (start, max(0, count))
        let places = max(1, min(ask.length, max(0, length - start)))
        return lay(ask, rows: 1, places: places)?.lines.first ?? LoomClusterLine(LoomLabelRow(), placed: [], runs: [], styles: text.styles, breaker: self)
    }

    package struct Laid {
        package let answer: LoomLabelLay
        package let rows: [LoomLabelRow]
        package let lines: [LoomClusterLine]
        package let source: LoomClusterLine?
        package let boxes: [LoomBlockBackdrop]
        package let spots: [LoomWantedSpot]
    }

    package func lay(_ ask: LoomLabelAsk, options: [LoomBlockOptions] = [], blocks: [LoomLayoutBlock] = [], wants: [LoomLabelWant] = [],
                     rows rowCount: Int, places: Int, initialMark: LoomClusterLine? = nil,
                     mark: (_ at: Int, _ styled: Bool) -> LoomClusterLine? = { _, _ in nil }) -> Laid? {
        var rows = [LoomLabelRow](repeating: LoomLabelRow(), count: rowCount)
        var placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: places)
        var runs = [LoomLabelRun](repeating: LoomLabelRun(), count: places)
        var boxes = [LoomBlockBackdrop](repeating: LoomBlockBackdrop(), count: blocks.count)
        var spots = [LoomWantedSpot](repeating: LoomWantedSpot(), count: wants.count)
        var wanted = NSRange(), letters: [LoomLabelLetter] = []
        var marked = initialMark
        var answer = LoomLabelLay()
        while true {
            let held = LoomLabelMark(id: marked?.breaker.id ?? 0, start: marked.map { $0.characterRange.location - $0.shift } ?? 0, length: marked?.characterRange.length ?? 0)
            answer = call { loom_label_lay($0, ask, held, options, options.count, blocks, blocks.count, wants, wants.count, wanted.location, wanted.length, letters, letters.count,
                                           &rows, rows.count, &placed, placed.count, &runs, runs.count, &boxes, boxes.count, &spots, spots.count) }
            let next = NSRange(location: answer.wantedStart, length: answer.wantedLength)
            if next.length > 0, next != wanted {
                wanted = next
                letters = text.letters(in: next, source: source)
            } else if answer.wantsMark, marked == nil, let created = mark(answer.markAt, answer.markStyled) {
                marked = created
            } else if answer.isShort {
                rows = [LoomLabelRow](repeating: LoomLabelRow(), count: answer.lines)
                if places > 0 || !wants.isEmpty || marked != nil {
                    placed = [LoomPlacedGlyph](repeating: LoomPlacedGlyph(), count: answer.glyphs)
                    runs = [LoomLabelRun](repeating: LoomLabelRun(), count: answer.runs)
                }
                boxes = [LoomBlockBackdrop](repeating: LoomBlockBackdrop(), count: answer.boxes)
                spots = [LoomWantedSpot](repeating: LoomWantedSpot(), count: answer.spots)
            } else {
                break
            }
        }
        guard answer.laid else { return nil }
        let styles = text.styles + (marked?.styles ?? [])
        var glyph = 0, run = 0
        let found = rows.prefix(answer.lines)
        var allLines = found.map { row -> LoomClusterLine in
            defer { (glyph, run) = (glyph + row.glyphs, run + row.runs) }
            if row.isMark, let marked { return marked }
            let glyphs = row.glyphs > 0 && glyph + row.glyphs <= placed.count ? Array(placed[glyph..<glyph + row.glyphs]) : []
            let lineRuns = row.runs > 0 && run + row.runs <= runs.count ? Array(runs[run..<run + row.runs]) : []
            return LoomClusterLine(row, placed: glyphs, runs: lineRuns, styles: styles, breaker: self)
        }
        let sourceLine = answer.hasSource && !allLines.isEmpty ? allLines.removeLast() : nil
        let shownRows = Array(answer.hasSource && !found.isEmpty ? found.dropLast() : found)
        return Laid(answer: answer, rows: shownRows, lines: allLines, source: sourceLine,
                    boxes: Array(boxes.prefix(answer.boxes)), spots: Array(spots.prefix(answer.spots)))
    }

    public func rest(at start: Int, offset: Double? = nil) -> LoomClusterLine {
        line(at: start, count: length - start, offset: offset)
    }

    public func lastLine(at start: Int, count: Int, width: CGFloat, truncation: LoomTextTruncation, token: () -> LoomClusterLine) -> (line: LoomClusterLine, source: LoomClusterLine) {
        let source = rest(at: start)
        if truncation == .end, start < length {
            let (contentsEnd, end) = paragraph(at: start)
            if contentsEnd < end, end < length {
                let paragraph = line(at: start, count: contentsEnd - start), mark = token()
                return (paragraph.cut(to: min(width, ceil(paragraph.metrics.width + mark.metrics.width)), truncation: .end, mark: mark), source)
            }
        }
        return (source.fitted(in: width, truncation: truncation, token: token) { _ in line(at: start, count: count) } ?? source, source)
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

    fileprivate func commonRuns(with earlier: LoomClusterText) -> Int {
        zip(runs, earlier.runs).lazy.prefix { $0.text.utf8.elementsEqual($1.text.utf8) }.reduce(0) { count, _ in count + 1 }
    }

    fileprivate func unchangedLength(since earlier: LoomClusterText, common: Int) -> Int {
        guard shaper === earlier.shaper else { return 0 }
        var same = 0
        while same < common, styles[same].spaces(like: earlier.styles[same]) { same += 1 }
        while same > 0, joinsPrevious(same) || earlier.joinsPrevious(same) { same -= 1 }
        return same == 0 ? 0 : NSMaxRange(runs[same - 1].range)
    }

    fileprivate func sameLength(as earlier: LoomClusterText, common: Int) -> Int {
        let length = common == 0 ? 0 : NSMaxRange(runs[common - 1].range)
        guard common < min(runs.count, earlier.runs.count) else { return length }
        let (new, old) = (runs[common], earlier.runs[common])
        guard !new.text.utf8.starts(with: old.text.utf8) else { return length + old.range.length }
        return zip(new.text.utf16, old.text.utf16).lazy.prefix { $0 == $1 }.reduce(length) { count, _ in count + 1 }
    }

    private func joinsPrevious(_ run: Int) -> Bool {
        run < runs.count && styles[run].shapes(like: styles[run - 1])
    }

    fileprivate var spans: [LoomLabelSpan] {
        runs.indices.map { LoomLabelSpan(end: NSMaxRange(runs[$0].range), style: $0) }
    }

    fileprivate var looks: [LoomLabelLook] {
        var alike = 0
        return styles.enumerated().map { index, style in
            if index > 0, !style.shapes(like: styles[index - 1]) { alike = index }
            return LoomLabelLook(ascent: Double(style.font.ascender), descent: Double(-style.font.descender), leading: Double(style.font.leading),
                                 gap: Double(style.gap), alike: alike, attached: style.attachment != nil, token: style.isToken)
        }
    }

    private func text(of runs: ClosedRange<Int>, in range: NSRange, source: NSString) -> String {
        guard range.location == self.runs[runs.lowerBound].range.location, NSMaxRange(range) == NSMaxRange(self.runs[runs.upperBound].range) else {
            return source.substring(with: range)
        }
        return runs.count == 1 ? self.runs[runs.lowerBound].text : self.runs[runs].map(\.text).joined()
    }

    fileprivate func letters(in selection: NSRange, source: NSString) -> [LoomLabelLetter] {
        let selected = selection.length == length ? string : source.substring(with: selection)
        var letters: [LoomLabelLetter] = []
        letters.reserveCapacity(selection.length)
        var first = selection.location == 0 ? 0 : runs.prefixEnd { NSMaxRange($0.range) <= selection.location }
        while first < runs.count, runs[first].range.location < NSMaxRange(selection) {
            let style = styles[first]
            var last = first
            if let width = style.attachment {
                let range = NSIntersectionRange(selection, runs[first].range)
                letters.append(LoomLabelLetter(location: range.location, length: range.length, advance: Double(width), hasColor: false))
                first += 1
                continue
            }
            while last + 1 < runs.count, runs[last + 1].range.location < NSMaxRange(selection), styles[last + 1].shapes(like: style) { last += 1 }
            let range = NSIntersectionRange(selection, NSUnionRange(runs[first].range, runs[last].range))
            for cluster in shaper.clusters(of: range == selection ? selected : text(of: first...last, in: range, source: source), style: style) {
                letters.append(LoomLabelLetter(location: range.location + cluster.range.location, length: cluster.range.length,
                                               advance: Double(cluster.advance), hasColor: cluster.hasColor))
            }
            first = last + 1
        }
        return letters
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

    public func layParagraph(ask: LoomLabelAsk, options: LoomBlockOptions, blocks: [LoomLayoutBlock],
                             wants: [LoomLabelWant], mark: (_ at: Int) -> LoomClusterLine) -> LoomParagraphFlow? {
        let rowCount = options.limit > 0 ? options.limit : max(1, min(length, 64))
        guard let laid = breaker().lay(ask, options: [options], blocks: blocks, wants: wants, rows: rowCount, places: length + 8,
                                       mark: { at, _ in mark(at) }) else { return nil }
        let rows = zip(laid.lines, laid.rows).map { line, row in
            LoomParagraphFlow.Row(line: line, location: row.location, length: row.length, x: CGFloat(row.x), y: CGFloat(row.y), boxed: row.boxed)
        }
        return LoomParagraphFlow(rows: rows, boxes: laid.boxes, width: CGFloat(laid.answer.width), turnedWidth: CGFloat(laid.answer.turnedWidth),
                                 height: CGFloat(laid.answer.height), boxWidth: CGFloat(laid.answer.boxWidth), truncated: laid.answer.truncated, spots: laid.spots)
    }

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
