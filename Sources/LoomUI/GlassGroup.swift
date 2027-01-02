import LoomCore
import LoomCoreAnimationCA
import LoomGeometry

final class LoomGlassTier {
    let host = LoomGlassHostView(frame: .zero)
    let group: LoomHostedGlassGroup
    let spacing: CGFloat
    weak var owner: LoomHostedGlassGroupSlot?
    var members: [LoomHostedGlassSlot] = []
    var size: CGSize = .zero
    var pendingSize: CGSize?

    init(_ group: LoomHostedGlassGroup, spacing: CGFloat) {
        self.group = group
        self.spacing = spacing
        host.clipsToBounds = false
        host.wantsLayer = true
        host.layer?.masksToBounds = false
        host.layerContentsRedrawPolicy = .never
        host.autoresizesSubviews = false
        group.view.frame = .zero
        host.addSubview(group.view)
    }
}

final class LoomHostedGlassGroupSlot {
    let spacing: CGFloat
    weak var layer: LoomLayer?
    var tiers: [LoomGlassTier] = []
    var membershipDirty = true
    var width: CGFloat = 0

    init(spacing: CGFloat) { self.spacing = spacing }

    var blends: Bool { spacing > 0 }
}

extension LoomGlassTier: LoomGlassTierMember {}

extension LoomPageLayers {
    func applyGlassGroup(_ layer: LoomLayer, spacing: CGFloat, width: CGFloat) {
        let enabled = glassGroupFactory != nil && hostView != nil
        if let previous = layer.surface?.glassGroup, previous.spacing != spacing || !enabled {
            recycleGlassGroup(previous)
            layer.surface?.glassGroup = nil
        }
        guard enabled else { return }
        let surface = layer.surfaceIfNeeded()
        let group = surface.glassGroup ?? LoomHostedGlassGroupSlot(spacing: spacing)
        if surface.glassGroup == nil {
            surface.glassGroup = group
            liveGlassGroups[ObjectIdentifier(group)] = group
            group.layer = layer
        }
        group.membershipDirty = true
        group.width = width
        for tier in group.tiers { layoutGlassTier(tier, in: group) }
    }

    private func layoutGlassTier(_ tier: LoomGlassTier, in group: LoomHostedGlassGroupSlot) {
        guard let layer = group.layer else { return }
        let size = CGSize(width: group.width, height: layer.bounds.height)
        tier.pendingSize = size == layer.bounds.size ? nil : layer.bounds.size
        guard tier.size != size else { return }
        tier.size = size
        tier.host.frame = CGRect(origin: .zero, size: size)
        tier.group.layout(size: size)
    }

    func glassTier(_ group: LoomHostedGlassGroupSlot?, index: Int) -> LoomGlassTier? {
        guard let group, let layer = group.layer else { return nil }
        if group.tiers.indices.contains(index) { return group.tiers[index] }
        guard index == group.tiers.count, let view = hostView?.appKitView, let root = view.layer as? LoomRootLayer,
              let tier = glassTierPool.acquire(existingCount: index, spacing: group.spacing, make: {
                  glassGroupFactory?(group.spacing).map { LoomGlassTier($0, spacing: group.spacing) }
              }), let backing = tier.host.layer else { return nil }
        tier.owner = group
        group.tiers.append(tier)
        root.pinned.insert(ObjectIdentifier(backing))
        view.addSubview(tier.host)
        layer.insertSublayer(backing, at: UInt32(index))
        layoutGlassTier(tier, in: group)
        return tier
    }

    func recycleGlassGroup(_ group: LoomHostedGlassGroupSlot) {
        for tier in group.tiers {
            while let member = tier.members.last { leaveGlassGroup(member, from: tier) }
            if let layer = tier.host.layer {
                (hostView?.hostLayer as? LoomRootLayer)?.pinned.remove(ObjectIdentifier(layer))
            }
            tier.host.removeFromSuperview()
            tier.host.layer?.removeFromSuperlayer()
            tier.owner = nil
            tier.size = .zero
            glassTierPool.recycle(tier)
        }
        group.tiers = []
        group.layer = nil
        liveGlassGroups[ObjectIdentifier(group)] = nil
    }

    func leaveGlassGroup(_ member: LoomHostedGlassSlot, from tier: LoomGlassTier) {
        if tier.owner?.blends == true {
            let view = member.glass.view
            for layer in member.placedLayers + ([view] + view.subviews).compactMap(\.layer) {
                for key in layer.animationKeys() ?? [] {
                    let path = (layer.animation(forKey: key) as? CAPropertyAnimation)?.keyPath ?? key
                    if LoomGlassPlacementCurve.isGeometryPath(path) { layer.removeAnimation(forKey: key) }
                }
            }
        }
        if member.pressTransform != nil { member.press(CATransform3DIdentity, spring: nil) }
        tier.members.removeAll { $0 === member }
        tier.group.remove(member.glass)
        member.glass.view.alphaValue = 1
        member.glass.view.frame = .zero
        member.group = nil
        member.placed = .null
        member.placedLayers = []
        member.refreshPlacement = false
        member.size = .zero
        member.generation = -1
    }

    func placeGlassGroups() {
        for group in liveGlassGroups.values where group.membershipDirty {
            group.membershipDirty = false
            let panes = group.layer?.sublayers?.last?.sublayers ?? []
            for tier in group.tiers {
                let ordered = panes.compactMap { layer -> LoomHostedGlassSlot? in
                    let slot = layer.rustGlassLayer?.surface?.hostedGlass
                    return slot?.group === tier ? slot : nil
                }
                if tier.members.elementsEqual(ordered, by: { $0 === $1 }) { continue }
                if ordered.count == tier.members.count && tier.group.setOrder(ordered.map(\.glass)) {
                    tier.members = ordered
                } else {
                    group.membershipDirty = true
                }
            }
        }
    }
}

extension LoomHostedGlassSlot {
    func press(_ transform: CATransform3D, spring: LoomSpring?) {
        guard let group, !CATransform3DEqualToTransform(pressTransform ?? CATransform3DIdentity, transform) else { return }
        pressTransform = CATransform3DIsIdentity(transform) ? nil : transform
        group.group.press(glass, transform: transform, spring: spring)
    }
}

extension CALayer {
    func isDescendant(of ancestor: CALayer) -> Bool {
        var c = superlayer
        while let x = c {
            if x === ancestor { return true }
            c = x.superlayer
        }
        return false
    }
}
