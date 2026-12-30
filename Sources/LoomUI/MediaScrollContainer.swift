import LoomCore

extension LoomView {
    func mediaContainer(for e: Element, placed: inout Set<ObjectIdentifier>) -> (view: LoomMediaScrollContainer, content: CALayer)? {
        guard let (x, s) = LoomMediaScrollPolicy.container(for: e, mediaFollowsScroll: mediaFollowsScroll, hostedViewsFollowScroll: hostedViewsFollowScroll, layer: {
            ($0.renderObject as? ScrollLayer).map { ($0, $0.horizontal, $0.superlayer != nil) }
        }) else { return nil }
        let id = ObjectIdentifier(x)
        if let settled = mediaContainers.settled(id, in: placed) { return (settled, s.content) }
        placed.insert(id)
        let container = mediaContainer(scroll: x)
        container.place(frame: mediaContainerFrame(x), content: s.content)
        applyContainerScale(container, scroll: x)
        clipMediaContainer(container, scroll: s)
        return (container, s.content)
    }

    func clipMediaContainer(_ container: LoomMediaScrollContainer, scroll: CALayer) {
        guard let containerLayer = container.layer else { return }
        let space = containerLayer.superlayer == nil ? scroll : containerLayer
        container.clip(to: LoomMediaScrollGeometry(above: scroll, upTo: renderer.root.superlayer, parent: { $0.superlayer }, clips: { layer in
            layer.masksToBounds ? layer.convert(layer.bounds, to: space) : nil
        }))
    }

    func mediaContainer(scroll x: Element) -> LoomMediaScrollContainer {
        let (container, isNew) = mediaContainers.open(ObjectIdentifier(x)) { LoomMediaScrollContainer(frame: .zero) }
        if isNew {
            addSubview(container)
            if !rustDeferredLayout { installMediaScrollOverlay(in: container) }
        }
        return container
    }

    func installMediaScrollOverlay(in container: LoomMediaScrollContainer? = nil) {
        guard let overlay = mediaScrollOverlay else { return }
        let host = rustDeferredLayout ? rustPage?.overlayHost() : mediaContainers.overlayHost(opened: container)
        guard let document = host?.document else { overlay.removeFromSuperview(); return }
        guard overlay.superview !== document else { return }
        document.overlay = overlay
        document.addSubview(overlay)
        raiseAboveNatives()
    }
}
