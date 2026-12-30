import CLoomBridge
import Foundation
import LoomCore
import LoomUI

final class TokenList {
    struct Token {
        let id: Int
        let part: UInt32
        let title: String
        let label: TextBlock
        let frame: CGRect
        let text: CGPoint
        let clear: CGRect
    }

    let link: ElementLink

    typealias Hit = LoomTokenHit<Token>

    let tokens: [Token]
    fileprivate let strip: LoomChipStrip
    var input: CGRect { strip.input.tokenRect }
    var height: CGFloat { strip.height }
    var removed: Set<UInt32> = []
    func presented() { removed.removeAll() }
    private let source: Value
    let width: CGFloat
    private let mirrored: Bool

    init(_ e: Element, _ type: Typesetter, width: CGFloat, after old: TokenList?) {
        link = e.link
        source = e.style.steps
        self.width = width
        let mirrored = e.rightToLeft
        self.mirrored = mirrored
        let items = LoomTokenFlow.read(source).map { (id: $0.id, title: $0.title.split(whereSeparator: \.isNewline).joined(separator: " ")) }
        let face = Face(family: Palette.system, size: 14, weight: Palette.weight("regular"))
        let room = Double(max(0, width - LoomTokenFlow.spacing.x * 2 - LoomTokenFlow.tokenChrome))
        let labels = items.map { item in
            let whole = type.line(item.title, face, Ink(0, 0, 0))
            return Double(whole.size.width) <= room ? whole : type.line(item.title, face, Ink(0, 0, 0), width: room)
        }
        let prior = old?.tokens.map { LoomChipPrior(id: Int64($0.id), part: $0.part) } ?? []
        let sizes = zip(items, labels).map { LoomChipMeasure(id: Int64($0.id), width: $1.size.width, height: $1.size.height) }
        var slots = [LoomChipSlot](repeating: .init(), count: items.count)
        strip = loom_chip_strip(prior, prior.count, sizes, sizes.count, old?.strip.last ?? 0, width, mirrored, &slots, items.count)
        tokens = items.indices.map { i in
            let slot = slots[i]
            return Token(id: items[i].id, part: slot.part, title: items[i].title, label: labels[i],
                         frame: slot.frame.tokenRect, text: slot.title.tokenRect.origin, clear: slot.clear.tokenRect)
        }
    }

    static func hint(_ e: Element) -> String { e.kind == .tokenField && e.style.steps.asList?.isEmpty == false ? "" : e.style.placeholder }

    static func face(_ e: Element, _ palette: Palette) -> Face {
        e.kind == .tokenField ? Face(family: Palette.system, size: 13, weight: Palette.weight("regular")) : palette.face(e.effectiveFont)
    }

    func suits(_ e: Element, width: CGFloat) -> Bool { width == self.width && e.rightToLeft == mirrored && e.style.steps == source }

    func removedIndices(in e: Element) -> [Int] {
        guard !removed.isEmpty, source == e.style.steps else { return [] }
        return tokens.indices.filter { removed.contains(tokens[$0].part) }
    }

    private func scroll(_ e: Element, to y: CGFloat = 0) -> LoomChipScroll {
        loom_chip_scroll(height, e.style.padding.vertical, e.style.padding.top, e.frame.height, e.scrollOffset.y, y)
    }

    func overflow(_ e: Element) -> CGFloat { scroll(e).overflow }
    func origin(_ e: Element) -> CGPoint { CGPoint(x: e.style.padding.leading, y: scroll(e).origin) }

    func area(_ e: Element) -> CGRect {
        let origin = origin(e)
        return input.offsetBy(dx: origin.x, dy: origin.y)
    }

    func hit(_ p: CGPoint, in e: Element) -> Hit? {
        let origin = origin(e), at = CGPoint(x: p.x - origin.x, y: p.y - origin.y)
        return LoomTokenHit(at: at, in: tokens, frame: \.frame, clear: \.clear, clearIsLocal: false, active: { !removed.contains($0.part) })
    }

    func reveal(_ part: UInt32?, in e: Element) {
        guard overflow(e) > 0 else { return }
        e.scrollOffset.y = scroll(e, to: (tokens.first { $0.part == part }?.frame ?? input).minY).reveal
    }

    var kept: [Token] { removed.isEmpty ? tokens : tokens.filter { !removed.contains($0.part) } }

    func key(_ name: String, selected: Bool, text: String) -> LoomTokenStep.Key? {
        let rtl = name == "left" && !mirrored && !selected && !text.isEmpty && LoomTextDirection.startsRightToLeft(text)
        return LoomTokenStep.Key(rawValue: name.withCString { loom_chip_key($0, name.utf8.count, mirrored, selected, text.isEmpty, rtl) })
    }
}

extension Typesetter {
    func tokens(_ e: Element, width: CGFloat) -> TokenList {
        let old = e.textLayout as? TokenList
        if let old, old.suits(e, width: width) { return old }
        let shown = (e.renderObject as? Look)?.fieldContent as? TokenList
        let made = TokenList(e, self, width: width, after: old ?? (shown?.link === e.link ? shown : nil))
        e.textLayout = made
        return made
    }

    func tokens(_ e: Element) -> TokenList { tokens(e, width: max(0, e.frame.width - e.style.padding.horizontal)) }
}
