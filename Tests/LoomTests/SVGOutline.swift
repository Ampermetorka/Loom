import Foundation
import LoomGeometry
@testable import LoomCore

extension VectorContent {
    func outlineBox(_ node: VectorNode, _ transform: CGAffineTransform = .identity) -> CGRect {
        var low = SIMD2<Double>(repeating: .infinity), high = SIMD2<Double>(repeating: -.infinity), start = SIMD2<Double>.zero, last = start
        func add(_ point: SIMD2<Double>) {
            low.replace(with: point, where: point .< low)
            high.replace(with: point, where: point .> high)
        }
        var offset = Int(node.pointStart)
        for raw in verbs[Int(node.verbStart)..<Int(node.verbStart + node.verbCount)] {
            guard let verb = VectorVerb(rawValue: raw) else { return .null }
            let from = last, end = offset + 2 * verb.pointCount
            let p = stride(from: offset, to: end, by: 2).map { i in
                let moved = CGPoint(x: CGFloat(points[i]), y: CGFloat(points[i + 1])).applying(transform)
                return SIMD2(Double(moved.x), Double(moved.y))
            }
            offset = end
            last = p.last ?? start
            if verb == .move { start = last }
            add(last)
            guard verb == .quad || verb == .cubic else { continue }
            let corners = [from] + p
            for axis in 0...1 {
                let slopes: [Double] = zip(corners, corners.dropFirst()).map { $1[axis] - $0[axis] }
                for t in Self.roots(slopes) where t > 0 && t < 1 { add(Self.point(corners, at: t)) }
            }
        }
        guard low.x <= high.x, low.y <= high.y else { return .zero }
        return CGRect(x: low.x, y: low.y, width: high.x - low.x, height: high.y - low.y)
    }

    static func point(_ corners: [SIMD2<Double>], at t: Double) -> SIMD2<Double> {
        var points = corners
        while points.count > 1 {
            points = zip(points, points.dropFirst()).map { (a: SIMD2<Double>, b: SIMD2<Double>) in a + (b - a) * t }
        }
        return points[0]
    }

    private static func roots(_ slopes: [Double]) -> [Double] {
        guard slopes.count == 3 else { return [slopes[0] / (slopes[0] - slopes[1])] }
        let bend: Double = slopes[2] - 2 * slopes[1] + slopes[0], half: Double = slopes[1] - slopes[0]
        let root: Double = max(0, half * half - bend * slopes[0]).squareRoot()
        return [(root - half) / bend, (-root - half) / bend, -slopes[0] / (2 * half)]
    }
}
