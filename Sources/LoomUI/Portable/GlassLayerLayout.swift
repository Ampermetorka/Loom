import Foundation

struct LoomGlassLayerLayout {
    struct Update {
        let frame: CGRect
        let radius: CGFloat
        let backdrop: [(name: String, value: CGFloat)]
    }

    private var size = CGSize.zero
    private var radius: CGFloat = -1

    mutating func update(size: CGSize, radius: CGFloat, includesBackdrop: Bool) -> Update? {
        let radius = max(0, min(radius, min(size.width, size.height) / 2))
        guard size != self.size || radius != self.radius else { return nil }
        self.size = size
        self.radius = radius
        let glass = LoomGlassMetrics.metrics(size)
        return Update(frame: CGRect(origin: .zero, size: size), radius: radius, backdrop: !includesBackdrop ? [] : [
            ("inputBleedAmount", glass.bleed), ("inputBleedHeight", glass.bleed),
            ("inputInnerRefractionAmount", glass.refraction), ("inputInnerRefractionHeight", glass.refractionHeight),
        ])
    }
}
