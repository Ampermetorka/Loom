import Foundation
import LoomCore
import LoomGeometry

extension Affine {
    init(_ t: CGAffineTransform) {
        self.init(a: Double(t.a), b: Double(t.b), c: Double(t.c), d: Double(t.d), tx: Double(t.tx), ty: Double(t.ty))
    }
}

extension VectorContent {
    func affine(_ index: Int32) -> Affine { Affine(transform(index)) }
}
