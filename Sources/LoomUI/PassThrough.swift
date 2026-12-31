import LoomCore

extension LoomView: LoomHitRoutingHost {
    func passesHits(_ id: ObjectIdentifier, _ policy: LoomNativeHitPolicy, isHitItself: Bool, clippedAt local: CGPoint?) -> Bool {
        policy.passes(isHitItself: isHitItself, isClipped: local.map { clippedAway(id, at: $0) } == true)
    }

    private func clippedAway(_ id: ObjectIdentifier, at local: CGPoint) -> Bool {
        guard let e = renderer.controls[id] else { return false }
        guard let owners = clipOwners[id] else { return rustPage?.slotClips(e, strips: natives[id]?.clipsToScrollViewport == true).contains { !LoomHitClip.contains(local, in: $0.rect, radius: $0.radius) } == true }
        return LoomHitClip.cuts(local, off: e, owners: owners, frame: { renderer.layerFrameInRoot($0) ?? rustPage?.inputFrame($0) })
    }

    var paintsBackground: Bool { content.backgroundColor.map { $0.alpha > 0 } == true }
}
