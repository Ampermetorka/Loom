import Foundation
import LoomCore

struct Quoted: Hashable {
    let range: NSRange
    let quote: LoomQuote
    let title: Span?
}

struct QuoteBox {
    let frame: CGRect
    let quote: LoomQuote
    let title: TextBlock?

    var header: CGRect? { TextQuoteMetrics.headerFrame(in: frame, hasHeader: title != nil) }
}

extension LoomRun {
    var opensHeader: Bool { quote.map { TextQuoteMetrics.opensHeader(link: $0.link, header: $0.header) } ?? false }
}

extension TextBlock {
    func shift(width: Double, align: Align) -> Double {
        let free = max(0, width - Double(size.width))
        switch align {
        case .center: return smooth ? free / 2 : (free / 2).rounded()
        case .end: return free
        default: return 0
        }
    }
}

extension Typesetter.Content {
    var hasLinks: Bool { marks.contains { $0.link != nil } || quotes.contains { $0.title != nil && $0.quote.link != nil } }
}

extension Typesetter.Placed {
    var corner: CGPoint { CGPoint(x: Double(origin.x) + block.shift(width: width, align: align), y: Double(origin.y)) }

    func isHeader(_ p: CGPoint) -> Bool { block.quotes.contains { $0.header?.offsetBy(dx: corner.x, dy: corner.y).contains(p) ?? false } }

    var headers: [(text: String, target: String, frame: CGRect)] {
        block.quotes.compactMap { box in
            guard let target = box.quote.link, let frame = box.header else { return nil }
            return (box.quote.header ?? "", target, frame.offsetBy(dx: corner.x, dy: corner.y))
        }
    }
}

extension Typesetter {
    func quoted(_ rich: LoomRichText, _ font: FontSpec) -> [Quoted] {
        var font = font
        font.weight = "medium"
        return rich.quotes.map { range, quote in
            Quoted(range: range, quote: quote, title: quote.header.flatMap { $0.isEmpty ? nil : Span(text: $0, face: palette.face(font)) })
        }
    }
}
