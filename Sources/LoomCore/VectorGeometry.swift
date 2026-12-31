import Foundation
import LoomGeometry

public enum LoomVectorGeometry {
    public static func uniformScale(a: Double, b: Double, c: Double, d: Double) -> Double? {
        let sx = hypot(a, b), sy = hypot(c, d)
        guard sx > 0, abs(sx - sy) <= sx * 1e-4, abs(a * c + b * d) <= sx * sy * 1e-4 else { return nil }
        return sx
    }

    public static func uniformScale(_ transform: CGAffineTransform) -> CGFloat? {
        uniformScale(a: Double(transform.a), b: Double(transform.b), c: Double(transform.c), d: Double(transform.d)).map { CGFloat($0) }
    }

    public static func strokeReach(width: Double, miterLimit: Double, mitered: Bool) -> Double {
        width / 2 * max(mitered ? miterLimit : 1, 2.0.squareRoot())
    }
}
