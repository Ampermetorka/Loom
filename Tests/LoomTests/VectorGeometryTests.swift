import Foundation
import LoomCore
import LoomGeometry
import XCTest

final class VectorGeometryTests: XCTestCase {
    func testUniformScaleAndStrokeReach() throws {
        XCTAssertEqual(try XCTUnwrap(LoomVectorGeometry.uniformScale(a: 2, b: 0, c: 0, d: 2)), 2, accuracy: 1e-12)
        XCTAssertEqual(try XCTUnwrap(LoomVectorGeometry.uniformScale(CGAffineTransform(rotationAngle: 0.5).concatenating(CGAffineTransform(scaleX: -3, y: 3)))), 3, accuracy: 1e-9)
        XCTAssertNotNil(LoomVectorGeometry.uniformScale(a: 1, b: 0, c: 0, d: 1.00005))
        XCTAssertNil(LoomVectorGeometry.uniformScale(a: 1, b: 0, c: 0, d: 1.001))
        XCTAssertNil(LoomVectorGeometry.uniformScale(a: 1, b: 0, c: 0.6, d: 0.8))
        XCTAssertNil(LoomVectorGeometry.uniformScale(a: 0, b: 0, c: 0, d: 0))

        XCTAssertEqual(LoomVectorGeometry.strokeReach(width: 6, miterLimit: 5, mitered: true), 15, accuracy: 1e-12)
        XCTAssertEqual(LoomVectorGeometry.strokeReach(width: 6, miterLimit: 5, mitered: false), 3 * 2.0.squareRoot(), accuracy: 1e-12)
        XCTAssertEqual(LoomVectorGeometry.strokeReach(width: 4, miterLimit: 1, mitered: true), 2 * 2.0.squareRoot(), accuracy: 1e-12)
    }

    func testNodeIsStroked() {
        var node = VectorNode()
        XCTAssertFalse(node.isStroked)
        node.stroke = .color(0xff00_00ff)
        XCTAssertTrue(node.isStroked)
        node.strokeWidth = 0
        XCTAssertFalse(node.isStroked)
    }
}
