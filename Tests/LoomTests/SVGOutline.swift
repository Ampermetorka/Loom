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
        steps(node) { verb, points in
            let from = last, p = points.map { point in
                let moved = CGPoint(x: point.x, y: point.y).applying(transform)
                return SIMD2(Double(moved.x), Double(moved.y))
            }
            last = p.last ?? start
            if verb == .move { start = last }
            add(last)
            guard verb == .quad || verb == .cubic else { return }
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

extension VectorContent {
    func polygons(_ node: VectorNode, limit: Int) -> [[SIMD2<Double>]]? {
        var lines: [[SIMD2<Double>]] = [], count = 0
        steps(node) { verb, points in
            let steps = verb == .quad || verb == .cubic ? 8 : 1
            count += steps
            guard count <= limit else { return }
            let p = points.map { SIMD2($0.x, $0.y) }
            guard verb != .move else { lines.append(p); return }
            guard let from = lines.last?.last, let last = p.last else { return }
            for step in 1...steps {
                let t = Double(step) / 8
                switch verb {
                case .quad: lines[lines.count - 1].append(Self.point([from, p[0], last], at: t))
                case .cubic: lines[lines.count - 1].append(Self.point([from, p[0], p[1], last], at: t))
                default: lines[lines.count - 1].append(last)
                }
            }
        }
        return count <= limit ? lines : nil
    }

    func isSimple(_ node: VectorNode) -> Bool {
        guard let lines = polygons(node, limit: 256) else { return false }
        let boxes = lines.map { line in
            line.reduce(into: (low: line[0], high: line[0])) { box, point in
                box.low.replace(with: point, where: point .< box.low)
                box.high.replace(with: point, where: point .> box.high)
            }
        }
        for (i, a) in boxes.enumerated() {
            for b in boxes[(i + 1)...] where a.low.x < b.high.x && b.low.x < a.high.x && a.low.y < b.high.y && b.low.y < a.high.y { return false }
        }
        return lines.allSatisfy(isSimple)
    }

    private func isSimple(_ line: [SIMD2<Double>]) -> Bool {
        var corners: [SIMD2<Double>] = []
        for point in line where point != corners.last { corners.append(point) }
        while corners.count > 1, corners.first == corners.last { corners.removeLast() }
        guard corners.count > 3 else { return true }
        func side(_ a: SIMD2<Double>, _ b: SIMD2<Double>, _ p: SIMD2<Double>) -> Double {
            let along: SIMD2<Double> = b - a, to: SIMD2<Double> = p - a
            return along.x * to.y - along.y * to.x
        }
        for i in 0..<corners.count - 2 {
            for j in (i + 2)..<corners.count where i > 0 || j < corners.count - 1 {
                let (a, b, p, q) = (corners[i], corners[i + 1], corners[j], corners[(j + 1) % corners.count])
                if side(a, b, p) * side(a, b, q) <= 0, side(p, q, a) * side(p, q, b) <= 0 { return false }
            }
        }
        return true
    }
}
