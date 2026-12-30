import XCTest
import LoomGeometry
@testable import LoomUI

final class LensLayoutPlanTests: XCTestCase {
    func testLayoutDecisions() {
        XCTAssertEqual(LoomLensLayoutPlan.highlightMatrix.count, 20)
        XCTAssertEqual(LoomLensLayoutPlan.setterSelectorName(for: "sourceLayer"), "setSourceLayer:")
        XCTAssertFalse(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: false, progress: 1))
        XCTAssertFalse(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: true, progress: 0))
        XCTAssertTrue(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: false, hasMetal: true, progress: 0.1))
        XCTAssertTrue(LoomLensLayoutPlan.hasSurface(hasSurfaceObject: true, hasMetal: false, progress: 0))
    }
}
