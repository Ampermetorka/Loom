import Foundation
import LoomCore
import LoomUI

extension LoomLetters: LoomPhysicsLetters {
    public func setTransform(_ index: Int, _ transform: P2LetterTransform) {
        setTransform(index, LoomTransform3D(affine: LoomTransform(a: transform.cos, b: transform.sin, c: -transform.sin, d: transform.cos, tx: transform.dx, ty: transform.dy)))
    }
}

extension LoomPhysicsPlugin {
    private var letterStats: (Int, Int) {
        guard var reader = view?.runtime.handle?.observe([.string("letterStats")]),
              let sets = reader.count(), let bodies = reader.count() else { return (0, 0) }
        return (sets, bodies)
    }

    public var activeLetterSets: Int { letterStats.0 }

    public var letterBodies: Int { letterStats.1 }
}
