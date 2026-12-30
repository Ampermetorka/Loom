import XCTest
import LoomGeometry
@testable import LoomUI

final class LensLayoutPlanTests: XCTestCase {
    func testLayoutDecisions() {
        XCTAssertEqual(LoomLensLayoutPlan.highlightMatrix.count, 20)
        XCTAssertEqual(LoomLensLayoutPlan.setterSelectorName(for: "sourceLayer"), "setSourceLayer:")
    }
}
