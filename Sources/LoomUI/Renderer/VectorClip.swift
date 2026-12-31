import Foundation
import LoomCore

extension VectorContent {
    func pathBounds(_ n: VectorNode, at transform: Affine, moves: Bool = false) -> CGRect {
        pathBounds(n, at: transform.cg, moves: moves)
    }
}
