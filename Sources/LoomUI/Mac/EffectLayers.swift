import Foundation
import LoomCore

final class LoomGradientLayer: LoomActionlessGradient {}

class LoomShapeLayer: LoomActionlessShape {}

final class LoomPathLayer: LoomShapeLayer {}

public enum LoomEffects {
    public static func shapeLayer(scale: CGFloat) -> CAShapeLayer {
        let layer = LoomPathLayer()
        layer.contentsScale = scale
        return layer
    }

    public static func gradientLayer(scale: CGFloat) -> CAGradientLayer {
        let layer = LoomGradientLayer()
        layer.contentsScale = scale
        return layer
    }

    public static func videoLayer() -> LoomVideoLayer {
        let layer = LoomVideoLayer()
        layer.delegate = LoomActionlessDelegate.shared
        return layer
    }

    public static func vectorPath(_ data: StaticString) -> CGPath? { LoomPathData.path(data.description) }

    public static func polygonPath(_ points: [CGPoint]) -> CGPath {
        let path = CGMutablePath()
        path.addLines(between: points)
        path.closeSubpath()
        return path
    }

    public static func ellipsesPath(_ rects: [CGRect]) -> CGPath {
        let path = CGMutablePath()
        for rect in rects { path.addEllipse(in: rect) }
        return path
    }

    static func pathTransform(_ path: CGPath, in bounds: CGRect, style: ElementStyle) -> CGAffineTransform {
        LoomEffectGeometry.pathTransform(boundingBox: path.boundingBoxOfPath, in: bounds, contentMode: style.contentMode)
    }

    static func outline(_ spec: LoomPathOutlineSpec) -> LoomPathOutline {
        LoomPathOutline(
            widths: spec.widths,
            cap: spec.cap == .round ? .round : spec.cap == .square ? .square : .butt,
            join: spec.join == .round ? .round : spec.join == .bevel ? .bevel : .miter
        )
    }

    static func outline(_ r: LoomRecord) -> LoomPathOutline? { LoomPathOutlineSpec(r).map(outline) }
}

extension CAGradientLayer: LoomGradientSpaceLayer {
    func gradientExtent(in root: CALayer) -> (top: CGFloat, height: CGFloat)? {
        guard superlayer != nil else { return nil }
        return (convert(bounds, to: root).minY, bounds.height)
    }

    func showGradientColors(_ colors: [CGColor]?) {
        if colors != nil || self.colors != nil { self.colors = colors }
    }
}

extension LoomView {
    var gradientSpaceStore: LoomGradientSpaceStore { renderer.gradientSpaces }

    func gradientSpaceDidChange(_ name: String) {
        guard renderer.gradientSpaces.hasBindings else { return }
        LoomLayerTransaction.begin(animated: false)
        renderer.gradientSpaces.resample(in: renderer.root, only: name)
        LoomLayerTransaction.commit()
    }
}
