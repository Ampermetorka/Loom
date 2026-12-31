import Foundation
import LoomCore
import LoomGeometry

public enum TransformImageResizeMode: Hashable {
    case fill(LoomColor)
    case blurBackground
    case none
    case fillTransparent
    case imageColor(LoomColor)
}

public enum TransformImageEmptyColor: Equatable, Hashable {
    case color(LoomColor)
    case fill(LoomColor)
    case gradient(colors: [LoomColor], intensity: CGFloat, rotation: Int32?)
}

public struct TransformImageArguments: Hashable {
    public let corners: LoomImageOptions
    public let imageSize: NSSize
    public let boundingSize: NSSize
    public let resizeMode: TransformImageResizeMode
    public let emptyColor: TransformImageEmptyColor?
    public let scale: CGFloat
    public let mirror: Bool
    public let someObject: Int

    public func hash(into hasher: inout Hasher) {
        hasher.combine(imageSize.width)
        hasher.combine(imageSize.height)
        hasher.combine(boundingSize.height)
        hasher.combine(boundingSize.width)
        hasher.combine(scale)
        hasher.combine(mirror)
        hasher.combine(someObject)
        hasher.combine(emptyColor)
        hasher.combine(resizeMode)
        hasher.combine(corners)
    }

    public var drawingSize: CGSize {
        LoomImageTransformOptionsPlan.drawingSize(boundingSize: boundingSize)
    }

    public var drawingRect: CGRect {
        CGRect(origin: .zero, size: boundingSize)
    }

    public init(corners: LoomImageOptions, imageSize: NSSize, boundingSize: NSSize, resizeMode: TransformImageResizeMode = .none, emptyColor: TransformImageEmptyColor? = nil, scale: CGFloat = System.backingScale, someObject: Int = 0, mirror: Bool = false) {
        self.corners = corners
        self.imageSize = LoomImageTransformOptionsPlan.clampedSize(imageSize, topLeft: corners.topLeft, topRight: corners.topRight)
        self.boundingSize = LoomImageTransformOptionsPlan.clampedSize(boundingSize, topLeft: corners.topLeft, topRight: corners.topRight)
        self.resizeMode = resizeMode
        self.emptyColor = emptyColor
        self.scale = scale
        self.someObject = someObject
        self.mirror = mirror
    }
}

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
