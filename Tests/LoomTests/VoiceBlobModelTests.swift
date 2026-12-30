import Foundation
import LoomCore
import XCTest

final class VoiceBlobModelTests: XCTestCase {
    func testInterpolatedOutlinesMatchTheShorterPointList() {
        let a = [CGPoint(x: -1, y: 1), CGPoint(x: 4, y: -2), CGPoint(x: 4, y: 3), CGPoint(x: 1, y: 2)]
        let b = [CGPoint(x: 2, y: 3), CGPoint(x: -3, y: 0), CGPoint(x: 5, y: 2)]
        for count in 0...a.count {
            let points = Array(a.prefix(count))
            for t: CGFloat in [0, 0.125, 0.5, 0.9, 1] {
                let expected = LoomVoiceBlobGeometry.outline(LoomVoiceBlobGeometry.lerp(points, b, t))
                let interpolated = (0..<min(count, b.count)).map { i in
                    CGPoint(x: points[i].x + (b[i].x - points[i].x) * t, y: points[i].y + (b[i].y - points[i].y) * t)
                }
                XCTAssertEqual(LoomVoiceBlobGeometry.outline(interpolated), expected)
            }
        }
    }

    func testOutlineUsesBothAdjacentLengthsAndClosesTheLastEdge() {
        let points = [CGPoint.zero, CGPoint(x: 3, y: 0), CGPoint(x: 3, y: 4)]
        let outline = LoomVoiceBlobGeometry.outline(points)
        XCTAssertEqual(outline.curves.map(\.end), [points[1], points[2], points[0]])
        for (i, curve) in outline.curves.enumerated() {
            let start = points[i], end = curve.end
            let length = hypot(end.x - start.x, end.y - start.y) * (4 / 3) * tan(.pi / 16) / sin(.pi / 8) / 2
            XCTAssertEqual(hypot(curve.control1.x - start.x, curve.control1.y - start.y), length, accuracy: 1e-10)
            XCTAssertEqual(hypot(curve.control2.x - end.x, curve.control2.y - end.y), length, accuracy: 1e-10)
        }
        XCTAssertTrue(LoomVoiceBlobGeometry.outline([]).curves.isEmpty)
        let single = LoomVoiceBlobGeometry.outline([points[1]])
        XCTAssertEqual(single.curves.map(\.end), [points[1]])
        XCTAssertEqual(LoomVoiceBlobGeometry.lerp(points, [.zero], 0.5), [.zero])
    }
}
