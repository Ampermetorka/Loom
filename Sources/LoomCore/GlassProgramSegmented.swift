import Foundation

public struct GlassProgramSegmented {
    public var layout: MetalGlassSegmentedLayout
    public var state: MetalGlassSegmentedLens.State
    public var dark: Bool
    public var key: Bool
    public var origin: CGPoint

    public init(layout: MetalGlassSegmentedLayout, state: MetalGlassSegmentedLens.State, dark: Bool, key: Bool, origin: CGPoint) {
        self.layout = layout
        self.state = state
        self.dark = dark
        self.key = key
        self.origin = origin
    }

    public var pillOffset: Double { dark ? 0.08 : -0.08 }
    public var labelOffset: Double { dark ? (key ? 0.95 : 0.2) : (key ? -1 : -0.3) }

    public static func labelBaseline(_ layout: MetalGlassSegmentedLayout, index: Int) -> CGPoint {
        let box = layout.labelTextBox(index)
        return CGPoint(x: box.minX + 1, y: box.minY + 10.75)
    }

    public func flexed(_ p: CGPoint) -> CGPoint {
        let size = layout.controlSize
        let fs = state.platter.scale
        let cc = CGPoint(x: origin.x + size.width / 2, y: origin.y + size.height / 2)
        return CGPoint(x: cc.x + fs * (p.x - size.width / 2), y: cc.y + fs * (p.y - size.height / 2))
    }

    public func flexed(_ r: CGRect) -> CGRect {
        let a = flexed(r.origin)
        return CGRect(x: a.x, y: a.y, width: r.width * state.platter.scale, height: r.height * state.platter.scale)
    }
}
