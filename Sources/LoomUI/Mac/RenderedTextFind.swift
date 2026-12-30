import LoomBridge
import LoomCore
import LoomCoreAnimationCA

struct LoomShownLetters { weak var layer: CALayer? }

struct LoomFindHighlightStore {
    var overlays: [CAShapeLayer] = [], texts: [LoomShownLetters] = []
    let hasOldHighlights = false
    mutating func clear() { overlays.forEach { $0.removeFromSuperlayer() }; overlays.removeAll() }
    func element(_ text: Int) -> Element? { nil }
    mutating func invalidate() { clear(); texts = [] }
}

extension LoomRenderedTextState { var overlays: [CAShapeLayer] { highlights.overlays } }

extension LoomView {
    static var typesetsElements: Bool { false }
    var findRevealScale: CGFloat { themeScale }

    func pageToFind() -> LoomBridgeObject? {
        guard let rustPage, rustPage.isLive else { return nil }
        rustPage.flushPendingSync()
        return runtime.pageSession?.handle
    }
    func searchMeasurer(_ projection: LoomTextFindProjection) -> TextMeasurer? { textSystem }
    func invalidateRenderedText() { accessibilityGroupContext = nil; dropRenderedText() }

    private func ink(_ leaf: inout LoomRustReader, size: CGSize, revealed: Bool) -> Value? {
        var style = Style()
        guard let text = leaf.readLeaf(into: &style) else { return nil }
        let key = textSystem.key(style, font: text.font, foreground: text.foreground)
        guard !key.secret else { return .int(0) }
        guard key.host == nil else { return .int(2) }
        guard let box = textSystem.cachedBox(key, width: size.width) else { return .int(1) }
        let origin = TextLayer.origin(box, bounds: CGRect(origin: .zero, size: size), inset: Insets(), align: style.pageTextFlow.align)
        return box.ink(at: origin, revealed: revealed, color: theme.color(text.foreground, default: "text"))
    }

    func readShownTexts(_ state: LoomRenderedTextState, _ page: LoomBridgeObject) -> [Value]? {
        guard var reply = page.observe([.string("findTexts"), .list(interactionHidden.map { .string($0) }), .bool(false)]) else { return nil }
        var texts: [Value] = []
        while !reply.isAtEnd {
            guard let node = reply.integer(4), let ordinal = reply.integer(4), let open = reply.byte(), let size = reply.size(), let length = reply.count(), var leaf = reply.slice(length) else { return nil }
            let layer = rustPage?.letters(Int(node), Int(ordinal))
            guard let text = ink(&leaf, size: layer?.bounds.size ?? size, revealed: open != 0) else { return nil }
            state.highlights.texts.append(LoomShownLetters(layer: layer))
            texts.append(text)
        }
        return texts
    }

    func hasOpenedSpoiler(_ element: Element) -> Bool { (element.renderObject as? TextLayer)?.revealed == true }

    func showFound(_ steps: inout LoomRustReader, from element: Element?) -> Bool { rustPage?.showText(&steps) == true }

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
}
