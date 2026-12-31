import Foundation
import LoomGeometry

struct Homography: Equatable {
    static let near = 1e-6

    var a = 1.0, b = 0.0, p = 0.0
    var c = 0.0, d = 1.0, q = 0.0
    var tx = 0.0, ty = 0.0, r = 1.0

    init() {}

    init(_ t: Affine) { (a, b, c, d, tx, ty) = (t.a, t.b, t.c, t.d, t.tx, t.ty) }

    init(_ m: LoomTransform3D) {
        (a, b, p) = (Double(m.m11), Double(m.m12), Double(m.m14))
        (c, d, q) = (Double(m.m21), Double(m.m22), Double(m.m24))
        (tx, ty, r) = (Double(m.m41), Double(m.m42), Double(m.m44))
    }

    init?(tilted m: LoomTransform3D) {
        guard m.m14 != 0 || m.m24 != 0 || m.m44 <= 0 else { return nil }
        self.init(m)
    }

    var determinant: Double { a * (d * r - q * ty) - b * (c * r - q * tx) + p * (c * ty - d * tx) }

    func then(_ o: Homography) -> Homography {
        var out = Homography()
        (out.a, out.b, out.p) = (a * o.a + b * o.c + p * o.tx, a * o.b + b * o.d + p * o.ty, a * o.p + b * o.q + p * o.r)
        (out.c, out.d, out.q) = (c * o.a + d * o.c + q * o.tx, c * o.b + d * o.d + q * o.ty, c * o.p + d * o.q + q * o.r)
        (out.tx, out.ty, out.r) = (tx * o.a + ty * o.c + r * o.tx, tx * o.b + ty * o.d + r * o.ty, tx * o.p + ty * o.q + r * o.r)
        return out
    }

    func depth(_ x: Double, _ y: Double) -> Double { x * p + y * q + r }

    func apply(_ x: Double, _ y: Double) -> (x: Double, y: Double)? {
        let w = depth(x, y)
        guard w >= Self.near else { return nil }
        return ((x * a + y * c + tx) / w, (x * b + y * d + ty) / w)
    }

    var inverse: Homography? {
        let k = determinant, largest = max(abs(a), abs(b), abs(c), abs(d))
        guard k.isFinite, abs(k) > 1e-12 * largest * largest * abs(r) else { return nil }
        var out = Homography()
        (out.a, out.b, out.p) = ((d * r - q * ty) / k, (p * ty - b * r) / k, (b * q - p * d) / k)
        (out.c, out.d, out.q) = ((q * tx - c * r) / k, (a * r - p * tx) / k, (p * c - a * q) / k)
        (out.tx, out.ty, out.r) = ((c * ty - d * tx) / k, (b * tx - a * ty) / k, (a * d - b * c) / k)
        return out
    }

    func back(_ x: Double, _ y: Double) -> (x: Double, y: Double)? {
        guard let inverse else { return nil }
        let w = inverse.depth(x, y)
        guard w > 0, w <= 1 / Self.near else { return nil }
        return ((x * inverse.a + y * inverse.c + inverse.tx) / w, (x * inverse.b + y * inverse.d + inverse.ty) / w)
    }
}
