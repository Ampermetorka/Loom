import Foundation
import LoomGeometry

package struct LoomFollowGeometry: Equatable {
    package let scaleX: CGFloat
    package let scaleY: CGFloat
    package let pivot: CGPoint

    package init(scaleX: CGFloat, scaleY: CGFloat, pivot: CGPoint) {
        self.scaleX = scaleX
        self.scaleY = scaleY
        self.pivot = pivot
    }

    package init(origin: CGPoint, unitX: CGPoint, unitY: CGPoint, source: CGPoint, follower: CGPoint) {
        self.init(scaleX: unitX.x - origin.x, scaleY: unitY.y - origin.y, pivot: CGPoint(x: source.x - follower.x, y: source.y - follower.y))
    }

    package func relative(_ transform: LoomTransform3D) -> LoomTransform3D {
        var moved = transform
        moved.m41 *= scaleX
        moved.m42 *= scaleY
        return moved.anchored(at: .zero, in: CGRect(origin: pivot, size: .zero))
    }

    package func scaled(x: CGFloat, y: CGFloat) -> LoomTransform3D {
        relative(LoomTransform3D(affine: LoomTransform(scaleX: x, y: y)))
    }

    package func turned(by angle: Double) -> LoomTransform3D {
        let mirrored = scaleX * scaleY < 0
        return relative(LoomTransform3D(affine: LoomTransform(rotationAngle: CGFloat(angle) * (mirrored ? -1 : 1))))
    }
}
