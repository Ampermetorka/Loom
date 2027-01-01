#if LOOM_PORTABLE
import Foundation
import LoomBridge
import LoomCore

public struct LoomShownText {
    public struct Glyph {
        public let range: NSRange
        public let rect: CGRect
        public let line: Int
        public init(range: NSRange, rect: CGRect, line: Int) { (self.range, self.rect, self.line) = (range, rect, line) }
    }
    public let string: String
    public let glyphs: [Glyph]
    public init(string: String, glyphs: [Glyph]) { (self.string, self.glyphs) = (string, glyphs) }
}

public struct LoomTextHighlight {
    public let element: Element
    public let rects: [CGRect]
    public let color: LoomColor
}

extension LoomRenderedTextState {
    var hasScrolled: Bool { scrolls.contains { $0.link.element?.scrollOffset != $0.offset } }
}

extension LoomView {
    func pageToFind() -> LoomBridgeObject? {
        surface.wakeForReading()
        return runtime.pageSession?.handle
    }

    func searchMeasurer(_ projection: LoomTextFindProjection) -> TextMeasurer? { surface.textMeasurer(projectionTheme(images: projection.image)) }

    private func glyphs(of element: Element, revealed: Bool, by measurer: TextMeasurer, hasImage: (String) -> Bool = { _ in true }) -> Value {
        let style = element.style
        guard style.counter.isEmpty, style.roll == .null, LoomHostText.id(style.spans) == nil, style.spans.isNull || LoomSpans.parse(style.spans).runs.allSatisfy({ $0.image.map(hasImage) ?? true }) else { return .int(2) }
        if element.textLayout == nil { _ = measurer.measureText(element, maxWidth: max(0, element.frame.width - style.padding.horizontal)) }
        guard let placed = surface.placedText(element, revealed: revealed, by: measurer) else { return .int(1) }
        return .list([.string(placed.string), .bool(revealed), .list(placed.glyphs.flatMap { glyph -> [Value] in
            let rect = glyph.rect
            return [.int(glyph.range.location), .int(glyph.range.length), .double(rect.minX), .double(rect.minY), .double(rect.width), .double(rect.height), .int(glyph.line)]
        })])
    }

    func readShownTexts(_ state: LoomRenderedTextState, _ page: LoomBridgeObject) -> [Value]? {
        guard var reply = page.observe([.string("findTexts"), .list(interactionHidden.map { .string($0) }), .bool(true)]) else { return nil }
        runtime.root.forEachInSubtree { if $0.kind.isScroll { state.scrolls.append(($0.link, $0.scrollOffset)) } }
        var glyphs: [Value] = []
        while let id = reply.integer(8) {
            let element = runtime.projectedElement(instance: UInt64(truncatingIfNeeded: id))
            glyphs.append(element.map { self.glyphs(of: $0, revealed: surface.revealsText(of: $0), by: layoutEngine.measurer) } ?? .int(1))
        }
        return glyphs
    }

    func invalidateRenderedText() { dropRenderedText() }
}
#endif
