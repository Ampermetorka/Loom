import LoomApp; import LoomCore
import LoomGeometry

struct LoomBackingTarget {
    private struct Part {
        weak var element: Element?
        let layer: LoomHostLayer
    }

    private let layer: LoomHostLayer?
    private let parts: [Part]
    private let layers: LoomElementCapture.BackingLayers

    init(_ element: Element, in view: any LoomPageView, withHosted: Bool) {
        let own = (view as? LoomView).flatMap { $0.rustPage?.isLive == true ? nil : $0 }
        own?.drawForItself(element)
        var parts: [Part] = []
        func collect(_ element: Element) {
            if let layer = element.renderObject as? LoomHostLayer {
                parts.append(Part(element: element, layer: layer))
            } else {
                for child in element.children where element.hostsChosenAlternative(child) && !child.style.hidden { collect(child) }
            }
        }
        if own != nil { collect(element) }
        self.parts = parts
        layers = LoomElementCapture.BackingLayers(parts.lazy.map(\.layer), of: element, in: view, withHosted: withHosted)
        layer = element.renderObject as? LoomHostLayer
    }

    func isAttached(_ element: Element, in view: any LoomPageView) -> Bool {
        if layers.onPage { return layers.isAttached(element, in: view) }
        guard element.renderObject === layer, !parts.isEmpty else { return false }
        return parts.allSatisfy { part in
            guard let content = part.element, content.renderObject === part.layer, content.rendered,
                  content === element || content.isDescendant(of: element) else { return false }
            return (view as? LoomView).map { LoomElementCapture.contains(part.layer, in: $0) } == true
        }
    }

    var contentsScale: CGFloat { parts.first.flatMap { LoomElementCapture.contentsScale(of: $0.layer) } ?? 1 }

    func frame(of element: Element, in view: any LoomPageView) -> CGRect {
        layers.onPage ? view.rowRect(of: element) : layer?.bounds ?? (view as? LoomView)?.renderedFrame(element) ?? .zero
    }

    func picture(of element: Element, in view: any LoomPageView, frame: CGRect, scale: CGFloat) -> LoomPixelImage? {
        if layers.onPage { return layers.picture(element, in: view, frame: frame, scale: scale) }
        if let layer { return LoomElementCapture.picture(of: layer, in: frame, scale: scale) }
        let shown = parts.compactMap { part in part.element.flatMap { element in (view as? LoomView).map { (part.layer, $0.renderedFrame(element)) } } }
        guard shown.count == parts.count else { return nil }
        return LoomElementCapture.picture(of: shown, in: frame, scale: scale)
    }

    func displayed(in frame: CGRect, element: Element?, view: any LoomPageView) -> (frame: CGRect, image: LoomPixelImage)? {
        layers.displayed(in: frame, view: view)
    }

    func conceal(_ hidden: Bool, element: Element?, in view: (any LoomPageView)?, for seconds: TimeInterval?) {
        layers.conceal(hidden, for: seconds)
    }
}
