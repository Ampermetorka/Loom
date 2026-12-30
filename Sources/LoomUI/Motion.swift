import Foundation
import LoomCore
import LoomCoreAnimation
import LoomCoreAnimationCA
import LoomGeometry

final class LoomRevealMask: LoomActionlessShape {}

extension LoomCurve {
    static let standard = LoomCurve.spring(response: 0.5, bounce: 0)
}

enum LoomSharedMove {
    static var additivePosition = LoomMoveTemplate(
        "position", make: LoomCellAnimations.additiveMove, reuse: LoomCellAnimations.reuse)
}

extension CALayer {
    func loomFrame(in ancestor: CALayer) -> CGRect {
        loomPlainOrigin(in: ancestor).map { CGRect(origin: $0, size: bounds.size) } ?? convert(bounds, to: ancestor)
    }

    fileprivate func loomPlainOrigin(in ancestor: CALayer) -> CGPoint? {
        var origin = CGPoint.zero
        var current: CALayer? = self
        while let node = current, node !== ancestor {
            let b = node.bounds
            guard b.origin == .zero else { return nil }
            if let loom = node as? LoomMotionLayer {
                guard !loom.modelHasTransform, !loom.modelHasSublayerTransform else { return nil }
                let pos = node.position
                origin.x += pos.x - b.width * loom.modelAnchorPoint.x
                origin.y += pos.y - b.height * loom.modelAnchorPoint.y
            } else {
                guard CATransform3DIsIdentity(node.transform), CATransform3DIsIdentity(node.sublayerTransform) else { return nil }
                let f = node.frame
                origin.x += f.minX
                origin.y += f.minY
            }
            current = node.superlayer
        }
        guard current === ancestor, ancestor.bounds.origin == .zero else { return nil }
        return origin
    }
}
