import Foundation
import LoomCore

extension LoomImagePipeline {
    static func raster(_ image: CGImage) -> CGImage? {
        guard let space = image.colorSpace, space.model == .rgb, image.bitsPerComponent == 8, let bitmap = LoomBitmap(width: image.width, height: image.height, space: space) else { return nil }
        bitmap.context.setBlendMode(.copy)
        bitmap.context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
        return bitmap.makeImage()
    }
}

extension LoomImageTransform {
    static func redrawn(_ image: CGImage, width: Int, height: Int, transform: CGAffineTransform) -> CGImage? {
        let space = LoomRasterSpace.canonical(image.colorSpace)
        let floating = image.colorSpace?.model == .rgb && image.bitmapInfo.contains(.floatComponents)
        guard let context = CGContext(data: nil, width: width, height: height,
                                      bitsPerComponent: floating ? image.bitsPerComponent : 8, bytesPerRow: 0,
                                      space: space, bitmapInfo: floating ? image.bitmapInfo.rawValue : LoomBitmap.bgra) else { return nil }
        context.concatenate(transform)
        context.draw(image, in: CGRect(origin: .zero, size: image.pixelSize))
        return context.makeImage()
    }

    public static func mappingPixels(_ image: CGImage, _ body: (inout [UInt8], Int, Int, Int) -> Void) -> CGImage {
        let width = image.width, height = image.height
        let space = LoomRasterSpace.canonical(image.colorSpace)
        guard let drawn = LoomBitmap.draw(width: width, height: height, space: space, { $0.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height)) }),
              let data = drawn.dataProvider?.data else { return image }
        var pixels = [UInt8](data as Data)
        body(&pixels, width, height, drawn.bytesPerRow)
        return LoomBitmap.image(pixels, width: width, height: height, bytesPerRow: drawn.bytesPerRow, space: space) ?? image
    }

    public static func tinted(_ image: CGImage, color: CGColor, space: CGColorSpace) -> CGImage {
        ImageLayer.tinted(image, color, space: space) ?? image
    }

    public static func drawSlice(_ img: CGImage, in ctx: CGContext, bounds: CGRect, insets: NSEdgeInsets, scale: CGFloat) {
        let size = CGSize(width: CGFloat(img.width) / scale, height: CGFloat(img.height) / scale)
        forEachSlice(size, in: bounds, insets: insets) { clip, image in
            ctx.saveGState()
            ctx.clip(to: clip)
            ctx.draw(img, in: image)
            ctx.restoreGState()
        }
    }
}
