import Foundation
import LoomGeometry

public enum LoomImageTransformOptionsPlan {
    public static func clampedSize(_ size: CGSize, topLeft: CGFloat, topRight: CGFloat) -> CGSize {
        let minSide = topLeft + topRight
        return CGSize(width: max(size.width, minSide), height: max(size.height, minSide))
    }

    public static func drawingSize(boundingSize: CGSize) -> CGSize {
        CGSize(width: max(boundingSize.width, 1), height: max(boundingSize.height, 1))
    }

    public static func hasValidPixelBuffer(bytesPerRow: Int, dataCount: Int, height: Int) -> Bool {
        bytesPerRow > 0 && height >= 0 && dataCount / bytesPerRow >= height
    }
}
