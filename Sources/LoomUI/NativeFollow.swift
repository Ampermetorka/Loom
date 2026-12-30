import Foundation
import LoomCore
import LoomCoreAnimation

extension LoomLayer {
    func noteFollowable(_ animation: CAAnimation, forKey key: String) {
        guard key != LoomGlassTouch.key, key != LoomView.pressScaleKey, !key.hasPrefix("loom.reveal."),
              LoomNativeFollow.isFollowable(animation, paths: LoomNativeFollow.layerPaths, repeating: true) else { return }
        if followStamps.count > 8 { followStamps = followStamps.filter { self.animation(forKey: $0.key) != nil } }
        followStamps[key] = LoomNativeFollow.stamp()
        followHub?.note(self)
    }

    func forgetFollowable(forKey key: String) -> Bool {
        guard !followStamps.isEmpty, followStamps.removeValue(forKey: key) != nil else { return false }
        return animation(forKey: key) != nil
    }

    func forgetAllFollowable() -> Bool {
        guard !followStamps.isEmpty else { return false }
        let attached = followStamps.keys.contains { animation(forKey: $0) != nil }
        followStamps.removeAll()
        return attached
    }
}

extension LoomView {
    static func drawsAppear(_ e: Element) -> Bool {
        guard let layer = e.renderObject as? LoomLayer, layer.animationKeys() != nil else { return false }
        return layer.animation(forKey: "appear") != nil || layer.animation(forKey: "appearOpacity") != nil
    }

    func noteFollowCandidate(_ id: ObjectIdentifier, _ control: LoomNativeControl) {
        guard rustPage?.slotFollowers.contains(id) != true, control.followsAncestorMotion || control.followsAncestorOpacity else { return }
        renderer.followHub.active = true
        renderer.followHub.pending.insert(id)
    }

    func suppressFollow(_ id: ObjectIdentifier, for duration: Double) {
        guard duration > 0, rustPage?.slotFollowers.contains(id) != true else { return }
        followSuppressed[id] = LoomNativeFollow.now() + duration + 0.05
        renderer.followHub.pending.insert(id)
    }

    func leavesVisibly(_ host: LoomHost) -> Bool {
        guard let view = host.appKitView else { return false }
        if view.superview === self { return true }
        if let raised = view.superview as? LoomRaisedView, raised.owner === self { return true }
        guard let document = view.superview as? LoomMediaScrollContainer.Document, let container = document.superview as? LoomMediaScrollContainer else { return false }
        return view.frame.offsetBy(dx: document.frame.minX, dy: document.frame.minY).intersects(container.bounds)
    }

    func dropFollowMirrors(_ host: LoomHost, live: Set<ObjectIdentifier>) {
        guard let layer = host.appKitView?.layer, followedTargets.contains(layer),
              !natives.contains(where: { live.contains($0.key) && $0.value.view === host }) else { return }
        followedTargets.release(layer)
    }

    func followStaticOpacity(_ control: LoomNativeControl, _ e: Element, _ container: LoomMediaScrollContainer?, level: Float? = nil) {
        let view = control.view
        if view.layer == nil { view.wantsLayer = true }
        guard runtime.hasOpacity || runtime.document.hasScrollPaths else {
            followedOpacity.reset(view)
            return
        }
        var product = level ?? Float(e.style.opacity), x = e.parent
        while let y = x {
            if let container, y.kind == .scroll, mediaContainers[ObjectIdentifier(y)] === container { break }
            product *= Float(y.style.opacity)
            x = y.parent
        }
        followedOpacity.apply(product, to: view)
    }

    func syncNativeMotion() {
        let hub = renderer.followHub
        guard !natives.isEmpty else {
            hub.deactivate()
            return
        }
        guard hub.hasWork else { return }
        hub.walks += 1
        hub.dirty.removeAll()
        let pending = hub.pending
        hub.pending.removeAll()
        var processed = Set<ObjectIdentifier>()
        for (id, control) in natives where rustPage?.slotFollowers.contains(id) != true {
            guard let e = controlElements[id], e.kind == .media, let superview = control.view.superview else { continue }
            let document = superview as? LoomMediaScrollContainer.Document
            guard superview === self || document != nil else { continue }
            if !pending.contains(id) {
                guard let layer = control.view.layer, followedTargets.contains(layer) else { continue }
                hub.dirtyWalks += 1
            }
            let opacity = control.followsAncestorOpacity
            let motion = control.followsAncestorMotion
            guard motion || opacity || !(control is LoomHostFramedControl) else { continue }
            if let until = followSuppressed[id], until <= LoomNativeFollow.now() { followSuppressed[id] = nil }
            var stop: ObjectIdentifier?
            if let container = document?.superview as? LoomMediaScrollContainer {
                var x = e.parent
                while let y = x {
                    if y.kind == .scroll, mediaContainers[ObjectIdentifier(y)] === container {
                        stop = ObjectIdentifier(y)
                        break
                    }
                    x = y.parent
                }
                guard let stop, let scroll = x else { continue }
                if opacity, processed.insert(stop).inserted, let containerLayer = container.layer,
                   containerLayer.superlayer != nil || container.superview?.layer != nil {
                    var previous = container.followedOpacity
                    LoomFollowedOpacity.apply(staticLevel(from: scroll, until: nil), to: containerLayer, previous: &previous)
                    container.followedOpacity = previous
                }
            }
            if control.view.layer == nil, motion || opacity { control.view.wantsLayer = true }
            guard let layer = control.view.layer, layer.superlayer != nil || superview.layer != nil else { continue }
            if followedTargets.contains(layer) { followedTargets.release(layer) }
            if opacity { followedOpacity.apply(staticLevel(from: e, until: stop), to: control.view) }
        }
    }

    private func staticLevel(from start: Element, until stop: ObjectIdentifier?) -> Float {
        guard runtime.hasOpacity else { return 1 }
        var product: Float = 1
        var x: Element? = start
        while let element = x {
            if let stop, ObjectIdentifier(element) == stop { break }
            product *= (element.renderObject as? FieldLayer)?.mediaLevel ?? Float(element.style.opacity)
            x = element.parent
        }
        return product
    }
}

extension LoomView {
    static let pressFollowKey = "loom.pressFollow"

    func followPress(of pressed: Element, layer host: LoomHostLayer) {
        guard !natives.isEmpty, let source = host.appKitLayer, source.animation(forKey: LoomView.pressScaleKey) != nil else { return }
        for (id, control) in natives where control.followsAncestorMotion {
            guard let e = controlElements[id], e.kind == .media, e.isDescendant(of: pressed), let superview = control.view.superview,
                  superview === self || superview is LoomMediaScrollContainer.Document else { continue }
            if control.view.layer == nil { control.view.wantsLayer = true }
            guard let layer = control.view.layer, let space = layer.superlayer ?? superview.layer else { continue }
            LoomNativeFollow.followPress(LoomView.pressScaleKey, from: source, on: LoomFollowTarget(layer: layer, space: space), mirrorKey: LoomView.pressFollowKey)
        }
    }

    func hasStaticScale(from start: Element) -> Bool {
        var x: Element? = start
        while let element = x {
            let style = element.style
            if style.scale != 1 || style.scaleX != 1 || style.scaleY != 1 { return true }
            x = element.parent
        }
        return false
    }

    func mediaContainerFrame(_ scroll: Element) -> CGRect {
        if nativesFollowAncestorScale, hasStaticScale(from: scroll) { return unposedFrameInRoot(scroll) }
        if let page = rustPage, page.isLive, let frame = page.shownFrame(of: scroll) ?? page.inputFrame(scroll) { return frame }
        guard let layer = layer(of: scroll), layer.superlayer != nil else { return .zero }
        return layer.convert(layer.bounds, to: content)
    }

    func applyContainerScale(_ container: LoomMediaScrollContainer, scroll: Element) {
        if nativesFollowAncestorScale { applyStaticScale(hasStaticScale(from: scroll) ? scroll : nil, to: container) }
    }

    func applyStaticScale(_ start: Element?, to host: LoomHost) {
        guard let layer = host.appKitView?.layer else { return }
        var scale = LoomFollowScale()
        if let space = layer.superlayer {
            let target = LoomFollowTarget(layer: layer, space: space)
            var x = start
            while let element = x {
                x = element.parent
                let style = element.style
                let sx = style.scale * style.scaleX, sy = style.scale * style.scaleY
                guard sx != 1 || sy != 1, let source = element.renderObject as? LoomLayer, let geometry = LoomFollowGeometry(source: source, target: target) else { continue }
                scale.add(x: sx, y: sy, geometry: geometry)
            }
        }
        scale.apply(to: layer)
    }
}
