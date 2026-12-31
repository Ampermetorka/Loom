import Foundation
import LoomCore
import XCTest

final class VoiceBlobModelTests: XCTestCase {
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
    }
}
