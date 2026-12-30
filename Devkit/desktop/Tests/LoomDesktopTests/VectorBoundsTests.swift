import LoomCompiler
import LoomCore
import XCTest
@testable import LoomRenderer

final class VectorBoundsTests: XCTestCase {
    private struct Span {
        var low = Double.infinity, high = -Double.infinity

        mutating func include(_ value: Double) { (low, high) = (min(low, value), max(high, value)) }

        mutating func quad(_ p: Double, _ q: Double, _ r: Double) {
            let a = p - 2 * q + r
            guard a != 0 else { return }
            for t in [(p - q) / a] where t > 0 && t < 1 { include(p + t * (2 * (q - p) + t * a)) }
        }

        mutating func cubic(_ p: Double, _ q: Double, _ r: Double, _ s: Double) {
            let a = s - p + 3 * (q - r), b = p - 2 * q + r, c = q - p, d = b * b - a * c
            var times: [Double] = []
            if a == 0 {
                if b != 0 { times = [-c / (2 * b)] }
            } else if d >= 0 {
                let k = b < 0 ? -b + d.squareRoot() : -b - d.squareRoot()
                if k != 0 { times = [k / a, c / k] }
            }
            for t in times where t > 0 && t < 1 { include(p + t * (3 * c + t * (3 * b + t * a))) }
        }
    }

    private func reference(_ content: VectorContent, _ node: VectorNode, at t: Affine, moves: Bool) -> CGRect {
        var x = Span(), y = Span(), last = (x: 0.0, y: 0.0), start = last
        content.steps(node) { verb, coordinates in
            let points = coordinates.map { t.apply($0.x, $0.y) }
            switch verb {
            case .move:
                (start, last) = (points[0], points[0])
                if moves { x.include(start.x); y.include(start.y) }
                return
            case .line: break
            case .quad: x.quad(last.x, points[0].x, points[1].x); y.quad(last.y, points[0].y, points[1].y)
            case .cubic: x.cubic(last.x, points[0].x, points[1].x, points[2].x); y.cubic(last.y, points[0].y, points[1].y, points[2].y)
            case .close: return last = start
            }
            for p in [last, points[points.count - 1]] { x.include(p.x); y.include(p.y) }
            last = points[points.count - 1]
        }
        return x.low <= x.high ? CGRect(x: x.low, y: y.low, width: x.high - x.low, height: y.high - y.low) : .null
    }

    func testRandomPathsKeepTheirBounds() {
        var random = SystemRandomNumberGenerator()
        for round in 0..<20_000 {
            var content = VectorContent(), node = VectorNode()
            for _ in 0..<Int.random(in: 0...24, using: &random) {
                let verb = VectorVerb(rawValue: .random(in: 0...4, using: &random))!
                content.verbs.append(verb.rawValue)
                for _ in 0..<verb.pointCount * 2 {
                    content.points.append(round % 3 == 0 || Bool.random(using: &random) ? Float(Int.random(in: -3...3, using: &random)) : .random(in: -1000...1000, using: &random))
                }
            }
            node.verbCount = Int32(content.verbs.count)
            func part(_ range: ClosedRange<Double>) -> Double { .random(in: range, using: &random) }
            let t = round % 3 == 0 ? Affine() : Affine(a: part(-3...3), b: part(-1...1), c: part(-1...1), d: part(-3...3), tx: part(-500...500), ty: part(-500...500))
            for moves in [false, true] {
                XCTAssertEqual(content.pathBounds(node, at: t, moves: moves), reference(content, node, at: t, moves: moves), "\(content.verbs) \(content.points)")
            }
        }
    }
}
