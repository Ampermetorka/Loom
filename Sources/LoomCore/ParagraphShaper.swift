import CLoomBridge
import Foundation

struct LoomParagraphShaper {
    private typealias Shape = LoomParagraphShape

    private let paragraph: LoomParagraph
    private let options: LoomParagraphOptions
    private let width: CGFloat
    private let font: LoomFont
    private let config: LoomBlockOptions
    private let height: CGFloat
    private var decorations = LoomParagraphDecorations()
    private var result: Shape

    init(paragraph: LoomParagraph, width: CGFloat, font: LoomFont, options: LoomParagraphOptions) {
        self.paragraph = paragraph
        self.options = options
        self.width = width
        self.font = font
        height = LoomTextBaseline.lineHeight(font)
        let spacing = options.lineSpacing ?? LoomTextBaseline.spacing(lineHeight: height)
        let lift = LoomTextBaseline.lift(font, lineHeight: height, spacing: spacing)
        let cut = options.cutouts.topLeading ?? options.cutouts.topTrailing
        config = LoomBlockOptions(length: paragraph.label.length, limit: options.lineLimit ?? 0, width: width,
                                  lineHeight: height, spacing: spacing, lift: lift, offset: options.baselineOffset,
                                  cutWidth: Double(cut?.width ?? 0), cutHeight: Double(cut?.height ?? 0),
                                  leadingCut: options.cutouts.topLeading != nil, hasCut: cut != nil, quote: false,
                                  clips: false, textView: options.rules == .textView)
        result = Shape(options: options)
        result.lineHeight = height
    }

    mutating func shape() -> LoomParagraphShape {
        var ask = LoomLabelAsk()
        (ask.length, ask.width, ask.reserve) = (-1, Double(width), Double(options.cutouts.bottomTrailing?.width ?? 0))
        ask.truncation = options.truncation == .middle ? 1 : options.truncation == .start ? 2 : 0
        if let laid = paragraph.shaped.layParagraph(ask: ask, options: config, blocks: paragraph.blocks.items, wants: [], mark: { at in
            paragraph.label.ellipsis(font: font, color: options.truncationColor ?? visibleColor(near: at))
        }) {
            result.truncated = laid.truncated
            let limit = options.lineLimit ?? 0
            for (index, row) in laid.rows.enumerated() {
                let isLastAllowed = limit > 0 && index == limit - 1
                let range = isLastAllowed ? sourceRange(of: row.line) : NSRange(location: row.location, length: row.length)
                let rtl = LoomTextDirection.isRightToLeftLine(index, lineLimit: options.lineLimit, starts: row.line.startsRightToLeft, contains: row.line.containsRightToLeft)
                let flush = rtl && (options.penFlush == 0 || options.penFlush == 1) ? 1 - options.penFlush : options.penFlush
                let frame = CGRect(x: row.x, y: row.y, width: ceil(row.line.metrics.inkWidth), height: result.lineHeight)
                let shaped = Shape.Line(line: row.line, range: range, frame: frame, flush: flush,
                                        isLastAllowedLine: isLastAllowed, isRightToLeft: rtl, startsInBlock: row.boxed)
                if paragraph.hasDecorations {
                    decorations.append(shaped, at: index, start: row.location, isTruncated: result.truncated,
                                       paragraph: paragraph, font: font)
                }
                result.lines.append(shaped)
            }
            let lastLineIsRTL = result.lines.last.map { $0.isLastAllowedLine && $0.isRightToLeft } ?? false
            result.size = CGSize(width: lastLineIsRTL ? laid.turnedWidth : laid.width, height: laid.height)
            result.blocks = laid.boxes.map {
                Shape.Block(index: $0.index, firstLine: NSRange(location: $0.start, length: $0.length),
                            frame: CGRect(x: 0, y: $0.y, width: laid.boxWidth, height: $0.height))
            }
            result.embeddedItems = decorations.place(in: result)
            result.decorations = decorations.items
        }
        if options.fillsWidth { result.size.width = max(result.size.width, width) }
        return result
    }

    private func sourceRange(of line: LoomShapedLine) -> NSRange {
        NSIntersectionRange(line.characterRange, NSRange(location: 0, length: paragraph.label.length))
    }

    private func visibleColor(near index: Int) -> LoomColor {
        let text = paragraph.label
        func visibleColor(_ location: Int, range: inout NSRange) -> LoomColor? {
            let value = text.foregroundColor(at: location, effectiveRange: &range) ?? .fallbackInk
            return value.alpha > 0 ? value : nil
        }
        let start = min(max(index, 0), text.length - 1)
        var location = start
        while location >= 0 {
            var range = NSRange()
            if let color = visibleColor(location, range: &range) { return color }
            location = range.location - 1
        }
        location = start + 1
        while location < text.length {
            var range = NSRange()
            if let color = visibleColor(location, range: &range) { return color }
            location = NSMaxRange(range)
        }
        return .fallbackInk
    }
}
