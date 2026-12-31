import Foundation
import LoomApp; import LoomCore

protocol LoomLinearGraySource {
    func mappingPremultipliedBGRA(_ convert: (inout [UInt8], Int, Int, Int) -> Bool) -> LoomPixelImage
}

extension LoomLinearGray {
    static func image(_ source: some LoomLinearGraySource) -> LoomPixelImage {
        source.mappingPremultipliedBGRA(convert)
    }
}

#if !canImport(CoreGraphics)
extension LoomPixelImage: LoomLinearGraySource {
    func mappingPremultipliedBGRA(_ convert: (inout [UInt8], Int, Int, Int) -> Bool) -> LoomPixelImage {
        var bytes = pixels
        guard convert(&bytes, width, height, bytesPerRow) else { return self }
        return LoomPixelImage(width: width, height: height, bytesPerRow: bytesPerRow, pixels: bytes) ?? self
    }
}
#endif
