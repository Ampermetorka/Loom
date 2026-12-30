import Foundation
import LoomCore
import LoomGeometry

extension LoomTransform3D {
    init?(_ e: Element) {
        guard e.kind != .scene3D, let matrix = LoomTransform3D(loom: e.style.transform) else { return nil }
        self = matrix
    }

    func turned(by spin: LoomRotation3D) -> LoomTransform3D { spin.isZero ? self : concatenating(spin.transform) }

    func flat(_ spin: LoomRotation3D, size: CGSize, anchor: CGPoint) -> Affine {
        let t = turned(by: spin)
        guard t.m14 != 0 || t.m24 != 0, size.width > 0, size.height > 0 else { return Affine(flat: t.flattened(around: .zero)) }
        let x = Double(size.width * anchor.x), y = Double(size.height * anchor.y)
        return Affine.translation(x, y).then(t.flat(size: size, anchor: anchor)).then(.translation(-x, -y))
    }

    func flat(size: CGSize, anchor: CGPoint) -> Affine {
        let w = Double(size.width), h = Double(size.height), ax = w * Double(anchor.x), ay = h * Double(anchor.y)
        func project(_ x: Double, _ y: Double) -> (x: Double, y: Double) {
            let k = max(0.01, x * Double(m14) + y * Double(m24) + Double(m44))
            return ((x * Double(m11) + y * Double(m21) + Double(m41)) / k, (x * Double(m12) + y * Double(m22) + Double(m42)) / k)
        }
        guard w > 0, h > 0 else { return .translation(Double(m41), Double(m42)) }
        let a = project(-ax, -ay), b = project(w - ax, -ay), c = project(-ax, h - ay), d = project(w - ax, h - ay)
        var out = Affine(a: (b.x + d.x - a.x - c.x) / (2 * w), b: (b.y + d.y - a.y - c.y) / (2 * w), c: (c.x + d.x - a.x - b.x) / (2 * h), d: (c.y + d.y - a.y - b.y) / (2 * h))
        let x = w / 2, y = h / 2
        out.tx = (a.x + b.x + c.x + d.x) / 4 + ax - out.a * x - out.c * y
        out.ty = (a.y + b.y + c.y + d.y) / 4 + ay - out.b * x - out.d * y
        return out
    }
}
