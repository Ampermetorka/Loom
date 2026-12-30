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

struct LoomFindHighlightStore {
    var highlight: (([LoomTextHighlight]) -> Void)?
    var scrolls: [LoomViewScrolling.Watched] = [], texts: [ElementLink?] = []
    var hasScrolled: Bool { scrolls.contains { $0.element?.scrollOffset != $0.offset } }
    private(set) var hasOldHighlights = false
    mutating func clear() { highlight?([]); highlight = nil; hasOldHighlights = false }
    func element(_ text: Int) -> Element? { texts.indices.contains(text) ? texts[text]?.element : nil }
    mutating func invalidate() { (scrolls, texts) = ([], []); hasOldHighlights = highlight != nil }
}

extension LoomRenderedTextState { var hasScrolled: Bool { highlights.hasScrolled } }

extension LoomView {
    static var typesetsElements: Bool { true }
    var findRevealScale: CGFloat { layoutEngine.scale }

    private var standalonePage: (LoomRustSession, [Value])? {
        guard let page = runtime.pageSession, !runtime.rustOnly, layoutEngine.hostedSession == nil else { return nil }
        return (page, [.double(bounds.width), .double(bounds.height), .double(LoomHostClock.now), .double(layoutEngine.interfaceScale), .double(layoutEngine.scale), .int(layoutEngine.rightToLeft ? 2 : 0), .null, .int(0)])
    }

    func pageToFind() -> LoomBridgeObject? {
        surface.wakeForReading()
        if let (page, settings) = standalonePage, !page.render(settings, []) { return nil }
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
        runtime.root.forEachInSubtree { if $0.kind.isScroll { state.highlights.scrolls.append(.init(element: $0, offset: $0.scrollOffset)) } }
        var glyphs: [Value] = []
        while let id = reply.integer(8) {
            let element = runtime.projectedElement(instance: UInt64(truncatingIfNeeded: id))
            state.highlights.texts.append(element?.link)
            glyphs.append(element.map { self.glyphs(of: $0, revealed: surface.revealsText(of: $0), by: layoutEngine.measurer) } ?? .int(1))
        }
        return glyphs
    }

    func hasOpenedSpoiler(_ element: Element) -> Bool { surface.revealsText(of: element) }

    func showFound(_ steps: inout LoomRustReader, from element: Element?) -> Bool {
        var hasMoved = false, scrolls = sequence(first: element, next: { $0?.parent }).lazy.compactMap { $0 }.filter(\.kind.isScroll).makeIterator()
        while !steps.isAtEnd {
            guard let at = steps.count(), let across = steps.byte(), let target = steps.double(), let owner = scrolls.next(), owner.kind == (across == 0 ? .scroll : .hscroll) else { return false }
            if across != 0 { scroll(owner, byX: target); continue }
            if let (page, settings) = standalonePage, !page.render(settings, [.list([.int(at), .double(target - owner.scrollOffset.y)])]) { return false }
            scroll(owner, toOffset: target, animated: false)
            hasMoved = true
        }
        if hasMoved { updateNow() } else { updateIfPending() }
        return true
    }

    func showFoundMarks(_ marks: [(text: Int, normal: [CGRect], selected: [CGRect])], in state: LoomRenderedTextState, color: LoomColor, selectedColor: LoomColor) -> Bool {
        let shown = marks.flatMap { mark -> [LoomTextHighlight] in
            guard let element = state.highlights.texts[mark.text]?.element else { return [] }
            return [(mark.normal, color), (mark.selected, selectedColor)].filter { !$0.0.isEmpty }.map { LoomTextHighlight(element: element, rects: $0, color: $1) }
        }
        guard !shown.isEmpty else { return true }
        state.highlights.highlight = { [weak surface] in surface?.highlight($0) }
        surface.highlight(shown)
        return true
    }

    func invalidateRenderedText() { dropRenderedText() }
}
#endif
