import CLoomHost
import Foundation

struct TracedPath {
    let t: Affine
    let size: CGSize
    var fill: UInt64 = 0
    var stroke: UInt64 = 0

    func fits(_ t: Affine, _ size: CGSize) -> Bool {
        self.size == size && self.t.a == t.a && self.t.b == t.b && self.t.c == t.c && self.t.d == t.d && self.t.tx == t.tx && self.t.ty == t.ty
    }
}
