import CLoomBridge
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

package struct LoomFollowedTurn: Equatable {
    package typealias Controls = (Double, Double, Double, Double)

    package private(set) var angles: [Double]
    package private(set) var times: [Double]

    package init?(_ stops: [Double], times keyTimes: [Double]?, from rest: Double, curves: [Controls]) {
        let keys = keyTimes ?? []
        let count = loom_follow_turn(stops, stops.count, keys, keys.count, rest, curves, curves.count, nil, nil, 0)
        guard count > 0 else { return nil }
        angles = Array(repeating: 0, count: count)
        times = Array(repeating: 0, count: count)
        guard loom_follow_turn(stops, stops.count, keys, keys.count, rest, curves, curves.count, &angles, &times, count) == count else { return nil }
    }
}
