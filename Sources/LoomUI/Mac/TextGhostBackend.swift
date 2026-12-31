import Foundation
import LoomApp; import LoomCore
import LoomCoreAnimationCA

extension SimpleLayer {
    func show(_ image: CGImage?, in color: CGColor) {
        let mask = SimpleLayer(frame: bounds)
        mask.contentsScale = contentsScale
        mask.contents = image
        backgroundColor = color
        self.mask = mask
    }

    func blur(_ image: CGImage?, radius: Double) {
        if filters == nil { filters = LoomVariableBlur.filter("gaussianBlur").map { [$0] } }
        setValue(radius, forKeyPath: "filters.gaussianBlur.inputRadius")
    }
}

public extension LoomRaster {
    static func text(size: CGSize, scale: CGFloat, space: CGColorSpace? = nil, flipped: Bool = true, draw: () -> Void) -> CGImage? {
        image(in: CGRect(origin: .zero, size: size), scale: scale, flipped: flipped, space: space ?? LoomRasterSpace.device) { context in
            _ = LoomHostInk.drawing(in: context, flipped: flipped, draw)
        }
    }
}

extension LoomCoreTextBackend.Label {
    func centeredPicture(size: CGSize, scale: CGFloat) -> LoomPixelImage? {
        let line = line, ink = line.inkBounds
        return LoomRaster.image(in: CGRect(origin: .zero, size: size), scale: scale, flipped: false, space: deviceColorSpace) { context in
            context.textPosition = LoomTextMeasure.centeredPen(for: ink, in: CGRect(origin: .zero, size: size), scale: scale)
            line.draw(in: context)
        }
    }
}
