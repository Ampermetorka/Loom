import CLoomBridge
import Foundation

public enum TextQuoteMetrics {
    public static let gap: CGFloat = 20
    public static let headerSpace: CGFloat = 20
    public static let headerBar: CGFloat = 22
    public static let headerInset: CGFloat = 8
    public static let bar: CGFloat = 3
    public static let radius: CGFloat = 3
    public static let fillAlpha: CGFloat = 0.1
    public static let codeFillAlpha: CGFloat = 0.25
    public static let headerFillAlpha: CGFloat = 0.2
    @inlinable public static func backgroundAlpha(code: Bool) -> CGFloat { code ? codeFillAlpha : fillAlpha }
    @inlinable public static func headerFrame(in frame: CGRect, hasHeader: Bool) -> CGRect? { hasHeader ? CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: headerBar) : nil }
    @inlinable public static func headerOrigin(in frame: CGRect, ascent: CGFloat, height: CGFloat) -> CGPoint { CGPoint(x: frame.minX + headerInset, y: frame.minY + headerBaseline(ascent: ascent, height: height)) }
    @inlinable public static func barFrame(in frame: CGRect, width: CGFloat = bar) -> CGRect { CGRect(x: frame.minX, y: frame.minY, width: width, height: frame.height) }
    public static func headerBaseline(ascent: CGFloat, height: CGFloat) -> CGFloat { floor((headerBar - height) / 2) - 1 + ceil(ascent) }

    public static func icon(_ size: CGSize, in box: CGRect, hasHeader: Bool) -> CGRect {
        let inset: CGFloat = hasHeader ? 3 : 4
        return CGRect(x: box.maxX - inset - size.width, y: box.minY + (hasHeader ? (headerBar - size.height) / 2 : inset), width: size.width, height: size.height)
    }
}

public protocol LoomQuoteBreaking {
    associatedtype Line: LoomFlowLine
    associatedtype Mark
    func layQuotes(options: LoomBlockOptions, blocks: [LoomLayoutBlock], truncation: UInt8,
                   mark: () -> Mark) -> (lines: [Line], origins: [CGPoint], width: CGFloat, height: CGFloat,
                                         truncated: Bool, boxes: [(frame: CGRect, quote: Int)], source: Line?)?
}

extension LoomClusterBreaker: LoomQuoteBreaking {
    public func layQuotes(options: LoomBlockOptions, blocks: [LoomLayoutBlock], truncation: UInt8,
                          mark: () -> LoomClusterLine) -> (lines: [LoomClusterLine], origins: [CGPoint], width: CGFloat, height: CGFloat,
                                                           truncated: Bool, boxes: [(frame: CGRect, quote: Int)], source: LoomClusterLine?)? {
        var ask = LoomLabelAsk()
        (ask.length, ask.width, ask.truncation) = (-1, options.width, truncation)
        let rowCount = options.limit > 0 ? options.limit : max(1, min(length, 64))
        guard let laid = lay(ask, options: [options], blocks: blocks, rows: rowCount, places: length + 8,
                             mark: { _, _ in mark() }) else { return nil }
        let origins = laid.rows.map { CGPoint(x: $0.x, y: $0.y) }
        let boxes = laid.boxes.map { (CGRect(x: 0, y: $0.y, width: laid.answer.boxWidth, height: $0.height), $0.index) }
        return (laid.lines, origins, CGFloat(laid.answer.width), CGFloat(laid.answer.height), laid.answer.truncated, boxes, laid.source)
    }
}

#if canImport(AppKit) && canImport(CoreText)
import CoreText

extension LoomTypesetter.Breaker: LoomQuoteBreaking {
    public func layQuotes(options: LoomBlockOptions, blocks: [LoomLayoutBlock], truncation: UInt8,
                          mark: () -> CTLine) -> (lines: [CTLine], origins: [CGPoint], width: CGFloat, height: CGFloat,
                                                  truncated: Bool, boxes: [(frame: CGRect, quote: Int)], source: CTLine?)? {
        var ask = LoomLabelAsk()
        (ask.length, ask.width, ask.truncation) = (-1, options.width, truncation)
        guard let laid = lay(ask, options: [options], blocks: blocks,
                             makeMark: { _, _ in mark() }) else { return nil }
        let origins = laid.rows.map { CGPoint(x: $0.x, y: $0.y) }
        let boxes = laid.boxes.map { (CGRect(x: 0, y: $0.y, width: laid.found.boxWidth, height: $0.height), $0.index) }
        return (laid.lines, origins, CGFloat(laid.found.width), CGFloat(laid.found.height), laid.found.truncated, boxes, laid.source)
    }
}
#endif

public struct TextQuoteLayout<Line: LoomFlowLine> {
    public private(set) var lines: [Line] = []
    public private(set) var origins: [CGPoint] = []
    public private(set) var width: CGFloat = 0
    public private(set) var height: CGFloat = 0
    public private(set) var truncated = false
    public private(set) var boxes: [(frame: CGRect, quote: Int)] = []
    public private(set) var source: Line?

    private static func layoutBlocks(_ quotes: [(range: NSRange, quote: LoomQuote)], headerWidths: [CGFloat?]) -> [LoomLayoutBlock] {
        quotes.enumerated().map { index, entry in
            let hasHeader = entry.quote.header != nil
            let measured = hasHeader && index < headerWidths.count
            return LoomLayoutBlock(start: entry.range.location, length: entry.range.length, id: index,
                                   padding: Double(entry.quote.space), trailing: TextQuoteMetrics.gap,
                                   header: hasHeader ? TextQuoteMetrics.headerSpace : 0,
                                   headerWidth: measured ? Double(headerWidths[index] ?? 0) : 0, measured: measured)
        }
    }

    public init<Breaker: LoomQuoteBreaking>(_ breaker: Breaker, length: Int, width: CGFloat, limit: Int,
                                            quotes: [(range: NSRange, quote: LoomQuote)], headerWidths: [CGFloat?],
                                            lineHeight: CGFloat, spacing: CGFloat, lift: CGFloat, truncation: UInt8, clips: Bool,
                                            mark: () -> Breaker.Mark) where Breaker.Line == Line {
        let blocks = Self.layoutBlocks(quotes, headerWidths: headerWidths)
        let options = LoomBlockOptions(length: length, limit: limit == .max ? 0 : limit, width: width, lineHeight: lineHeight,
                                       spacing: spacing, lift: lift, offset: 0, cutWidth: 0, cutHeight: 0,
                                       leadingCut: false, hasCut: false, quote: true, clips: clips, textView: false)
        if let laid = breaker.layQuotes(options: options, blocks: blocks, truncation: truncation, mark: mark) {
            (lines, origins, self.width, height, truncated, boxes, source) = laid
        } else {
            height = lineHeight + spacing
        }
    }
}
