import Foundation
import LoomGeometry

public enum LoomParabola {
    static func point(from a: CGPoint, to b: CGPoint, elevation: CGFloat, at k: Double) -> CGPoint {
        let x = a.x * (1 - k) + b.x * k
        if abs(a.y - b.y) < 5 && abs(a.x - b.x) < 5 { return CGPoint(x: x, y: a.y * (1 - k) + b.y * k) }
        let m = a.y + (a.y > b.y ? elevation : -elevation)
        return CGPoint(x: x, y: a.y * 2 * (k - 0.5) * (k - 1) - m * 4 * k * (k - 1) + b.y * 2 * k * (k - 0.5))
    }

    public static func points(from a: CGPoint, to b: CGPoint, elevation: CGFloat, count: Int = 10) -> [CGPoint] {
        (0..<count).map { point(from: a, to: b, elevation: elevation, at: Double($0) / Double(count - 1)) }
    }
}
