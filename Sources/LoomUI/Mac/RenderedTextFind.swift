import CLoomBridge
import LoomBridge
import LoomCore
import LoomCoreAnimationCA

struct LoomRenderedTextEntry {
    weak var element: Element?, layer: CALayer?, box: TextBox?
    let sourceRange: NSRange, glyphs: LoomFindGlyphGroup, flatGeneration: Int?, revealed: Bool
    var rust = false, searchPath: [Int]? = nil
    var text: NSString? { box?.string }
}

struct LoomFindHighlightStore {
    var overlays: [CAShapeLayer] = [], texts: [LoomRenderedTextEntry] = []
    let hasOldHighlights = false
    mutating func clear() { overlays.forEach { $0.removeFromSuperlayer() }; overlays.removeAll() }
    mutating func invalidate() { clear(); texts = [] }
}

extension LoomRenderedTextState { var overlays: [CAShapeLayer] { highlights.overlays } }

private extension LoomFindGlyph {
    func numbers(at origin: CGPoint = .zero) -> [Value] {
        [.int(range.location), .int(range.length), .double(rect.minX + origin.x), .double(rect.minY + origin.y), .double(rect.width), .double(rect.height), .int(line)]
    }
}

extension LoomView {
    static var typesetsElements: Bool { false }
    var findRevealScale: CGFloat { themeScale }

    func pageToFind() -> LoomBridgeObject? { rustPage?.isLive == true ? runtime.pageSession?.handle : nil }
    func searchMeasurer(_ projection: LoomTextFindProjection) -> TextMeasurer? { textSystem }
    func invalidateRenderedText() { accessibilityGroupContext = nil; dropRenderedText() }

    func readShownTexts(_ state: LoomRenderedTextState, _ page: LoomBridgeObject, limit: Int) -> [Value]? {
        guard let rustPage, rustPage.isLive else { return nil }
        let seen = LoomRenderedTextState()
        let codes: [LoomRenderedTextSnapshot.Omission: Int] = [.unrealizedContent: 1, .unsupportedContent: 2, .limitExceeded: 4, .pendingUpdate: 8]
        var budget = limit, texts: [(entry: LoomRenderedTextEntry, glyphs: [Value])] = []
        let omitted = rustPage.findText(seen, &budget).omissions.reduce(0) { $0 | (codes[$1] ?? 0) }
        for entry in seen.entries {
            let glyphs = entry.glyphs.glyphs.flatMap { $0.numbers() }
            if let last = texts.last?.entry, last.searchPath == entry.searchPath, last.layer === entry.layer { texts[texts.count - 1].glyphs += glyphs } else { texts.append((entry, glyphs)) }
        }
        guard page.observe([.string("findTexts"), .list(texts.flatMap { $0.entry.searchPath ?? [] }.map { .int($0) }), .int(omitted)]) != nil else { return nil }
        state.highlights.texts = texts.map(\.entry)
        return texts.map { .list([.string($0.entry.text.map { $0 as String } ?? ""), .bool($0.entry.revealed), .list($0.glyphs)]) }
    }

    func hasOpenedSpoiler(_ element: Element) -> Bool { (element.renderObject as? TextLayer)?.revealed == true }

    func showFoundRow(_ target: inout LoomRustReader, of list: Element) -> Bool { target.count().map { rustPage?.showRow(list, $0) == true } ?? false }

    func reveal(_ match: LoomRenderedTextMatch) -> Bool {
        guard let state = renderedTextState, let mark = foundMarks([match])?.first, let page = rustPage, page.isLive else { return false }
        return page.revealText(state.highlights.texts[mark.text], mark.normal)
    }

    func showFoundMarks(_ marks: [(text: Int, normal: [CGRect], selected: [CGRect])], in state: LoomRenderedTextState, color: CGColor, selectedColor: CGColor) -> Bool {
        guard layer != nil else { return false }
        LoomLayerTransaction.begin(animated: false); defer { LoomLayerTransaction.commit() }
        for mark in marks {
            guard let layer = state.highlights.texts[mark.text].layer else { continue }
            for (rects, fill) in [(mark.normal, color), (mark.selected, selectedColor)] where !rects.isEmpty {
                let path = CGMutablePath(), overlay = CAShapeLayer(); path.addRects(rects)
                (overlay.actions, overlay.path, overlay.fillColor) = (["path": NSNull(), "fillColor": NSNull(), "position": NSNull(), "bounds": NSNull()], path, fill)
                layer.addSublayer(overlay); state.highlights.overlays.append(overlay)
            }
        }
        return true
    }

    func findClip(in source: CALayer, viewport: Bool, scrolls: Set<ObjectIdentifier>? = nil) -> CGRect? {
        Self.findClip(in: source, root: layer, viewport: viewport, scrolls: scrolls ?? (rustPage?.isLive == true ? rustPage?.scrollClipLayers() ?? [] : []))
    }
    private static func findClip(in source: CALayer, root: CALayer?, viewport: Bool, scrolls: Set<ObjectIdentifier> = []) -> CGRect? {
        guard let root else { return nil }
        let bounds = (source as? TextLayer).map { $0.bounds.insetBy(dx: -$0.rasterOutset.width, dy: -$0.rasterOutset.height) } ?? source.bounds
        let layers = sequence(first: source, next: \.superlayer).lazy.map { ancestor -> FindClipLayer in
            let shader = (ancestor as? LoomLayer)?.shader != nil, filters = (ancestor as? LoomLayer)?.hasFilters == true
            let affine = CATransform3DIsAffine(ancestor.transform), identity = CATransform3DIsIdentity(ancestor.sublayerTransform)
            let isPlain = loom_find_plane(ancestor.isHidden, Double(ancestor.opacity), ancestor.mask != nil, shader, filters, affine, identity)
            return FindClipLayer(isRoot: ancestor === root, isPlain: isPlain, clips: ancestor.masksToBounds, scrolls: ancestor is ScrollLayer || scrolls.contains(ObjectIdentifier(ancestor)), cornerRadius: ancestor.cornerRadius) {
                let from = viewport ? (ancestor.presentation() ?? ancestor) : ancestor, to = viewport ? (source.presentation() ?? source) : source
                return FindClipLayer.Placement(zero: from.convert(CGPoint.zero, to: to), x: from.convert(CGPoint(x: 1, y: 0), to: to),
                                               y: from.convert(CGPoint(x: 0, y: 1), to: to), bounds: from.convert(ancestor.bounds, to: to))
            }
        }
        return FindClip.rect(bounds, through: layers, viewport: viewport)
    }
}
