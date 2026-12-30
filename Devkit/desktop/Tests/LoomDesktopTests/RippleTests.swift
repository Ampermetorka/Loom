@testable import LoomRenderer
import LoomCore
import XCTest

final class RippleTests: XCTestCase {
    func testVeryLargeWavesKeepABoundedOutline() {
        let circle = ConvexShape.circle(.zero, 1e20)
        XCTAssertGreaterThan(circle.count, 2)
        XCTAssertLessThanOrEqual(circle.count, 512)
        XCTAssertTrue(circle.allSatisfy { $0.x.isFinite && $0.y.isFinite })
        XCTAssertTrue(ConvexShape.circle(.zero, .infinity).isEmpty)
    }

    func testTheCircleIsCutToTheRoundedCorners() {
        func area(_ points: [CGPoint]) -> Double {
            points.indices.reduce(0) { sum, i in
                let a = points[i], b = points[(i + 1) % points.count]
                return sum + Double(a.x * b.y - b.x * a.y) / 2
            }
        }
        let rect = CGRect(x: 10, y: 20, width: 100, height: 40), corners = 100 * 40 - (4 - Double.pi) * 144
        let outline = ConvexShape.rectangle(rect, Radii(12))
        XCTAssertEqual(area(outline), corners, accuracy: 4)
        func cut(_ x: Double, _ y: Double, _ radius: Double) -> [CGPoint] { ConvexShape.intersection(ConvexShape.circle(CGPoint(x: x, y: y), radius), outline) }
        XCTAssertEqual(area(cut(60, 40, 10)), Double.pi * 100, accuracy: 4)
        XCTAssertEqual(area(cut(60, 40, 200)), corners, accuracy: 4)
        XCTAssertEqual(area(cut(110, 40, 8)), Double.pi * 32, accuracy: 4)
        XCTAssertTrue(cut(200, 200, 50).isEmpty)
        for p in cut(10, 20, 30) {
            XCTAssertTrue(rect.insetBy(dx: -0.01, dy: -0.01).contains(p))
            if p.x < 22, p.y < 32 { XCTAssertLessThanOrEqual(hypot(p.x - 22, p.y - 32), 12.01) }
        }
    }
}
