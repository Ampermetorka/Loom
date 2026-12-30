import LoomCore
import XCTest
import LoomGeometry
@testable import LoomUI

final class MediaScrollMaskPlanTests: XCTestCase {
    func testMaskAndFrameDecisions() {
        XCTAssertFalse(LoomMediaScrollMaskPlan.shouldKeepMask(visibleRect: nil))
        XCTAssertTrue(LoomMediaScrollMaskPlan.shouldKeepMask(visibleRect: CGRect(x: 0, y: 0, width: 10, height: 10)))
        XCTAssertFalse(LoomMediaScrollMaskPlan.shouldUpdateFrame(current: .zero, next: .zero))
        XCTAssertTrue(LoomMediaScrollMaskPlan.shouldUpdateFrame(current: .zero, next: CGRect(x: 0, y: 0, width: 10, height: 10)))
    }
}
