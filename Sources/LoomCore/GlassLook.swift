import LoomGeometry

public struct MetalGlassLook: Equatable {
    public var dark = false
    public var clear = false
    public var keyWindow = true
    public var interacting = false
    public var tint: [Double]?
    public var radius: CGFloat = 16
    public var clip = false
    public var contentLensing = false
    public var outlineBlur: CGFloat?
    public var lensDepth: CGFloat?
    public var elevation: CGFloat?
    public var flatten: CGFloat?
    public var clarity: CGFloat?

    public init() {}

    public init(_ spec: LoomGlassSpecPolicy, keyWindow: Bool, interacting: Bool, tint: [Double]?) {
        (dark, clear, radius, clip, contentLensing) = (spec.dark, spec.clear, spec.radius, spec.clip, spec.contentLensing)
        (self.keyWindow, self.interacting, self.tint) = (keyWindow, interacting, tint)
        (outlineBlur, lensDepth) = (spec.outlineBlur, spec.lensDepth)
        flatten = spec.flatten
        elevation = spec.elevation
        clarity = spec.clarity
    }

    public static func isGlass(_ backdrop: Value) -> Bool {
        guard case let .record(fields) = backdrop, fields["material"]?.text == "glass" else { return false }
        return fields["look"]?.text != "baked" && fields["forceBlur"]?.isTruthy != true
    }

    public static func isBaked(_ backdrop: Value) -> Bool {
        guard case let .record(fields) = backdrop, fields["material"]?.text == "glass" else { return false }
        return fields["look"]?.text == "baked"
    }
}
