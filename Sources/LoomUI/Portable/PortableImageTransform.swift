#if LOOM_PORTABLE
import Foundation
import LoomApp; import LoomCore
import LoomGeometry

extension LoomImagePipeline {
    static func raster(_ image: LoomPixelImage) -> LoomPixelImage? { image }
}

extension LoomImageTransform {
    static func redrawn(_ image: LoomPixelImage, width: Int, height: Int, transform: CGAffineTransform) -> LoomPixelImage? {
        var drawing = LoomPictureDrawing(size: CGSize(width: CGFloat(width), height: CGFloat(height)))
        drawing.transform = transform
        drawing.draw(image, in: CGRect(origin: .zero, size: image.pixelSize), quality: .none, blend: .copy)
        return drawing.image()
    }
}
#endif
