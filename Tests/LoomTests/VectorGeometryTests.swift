import LoomCore
import XCTest

final class VectorGeometryTests: XCTestCase {
    func testNodeIsStroked() {
        var node = VectorNode()
        XCTAssertFalse(node.isStroked)
        node.stroke = .color(0xff00_00ff)
        XCTAssertTrue(node.isStroked)
        node.strokeWidth = 0
        XCTAssertFalse(node.isStroked)
    }
}
