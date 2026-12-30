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
}
