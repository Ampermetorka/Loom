import LoomApp; import LoomGeometry
import Foundation
import LoomCore

extension CGImage: LoomLinearGraySource {
    func mappingPremultipliedBGRA(_ convert: (inout [UInt8], Int, Int, Int) -> Bool) -> LoomPixelImage {
        guard let drawn = LoomBitmap.draw(width: width, height: height, space: LoomRasterSpace.sRGB, { $0.draw(self, in: CGRect(x: 0, y: 0, width: width, height: height)) }),
              let source = drawn.dataProvider?.data else { return self }
        var bytes = [UInt8](source as Data)
        guard convert(&bytes, drawn.width, drawn.height, drawn.bytesPerRow) else { return self }
        return LoomBitmap.image(bytes, width: drawn.width, height: drawn.height, bytesPerRow: drawn.bytesPerRow, space: LoomRasterSpace.sRGB) ?? self
    }
}
