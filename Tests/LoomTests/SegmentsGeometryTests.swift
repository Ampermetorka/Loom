import LoomCore
import XCTest

final class SegmentsGeometryTests: XCTestCase {
    func testAMenuGetsTheTitleUnderThePointer() {
        let slots = [CGRect(x: 3, y: 3, width: 40, height: 34), CGRect(x: 43, y: 3, width: 60, height: 34)]
        XCTAssertEqual([2.9, 3, 42.9, 43, 102.9, 103].map { LoomSegmentsGeometry.slot(at: $0, frames: slots) }, [nil, 0, 0, 1, 1, nil])
        XCTAssertNil(LoomSegmentsGeometry.slot(at: 3, frames: []))
    }
}
