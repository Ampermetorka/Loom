import XCTest
import LoomGeometry
@testable import LoomUI

final class GlassTierLayoutPlanTests: XCTestCase {
    func testTierAndPoolLimits() {
        XCTAssertTrue(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 2))
        XCTAssertFalse(LoomGlassTierLayoutPlan.canAllocateTier(existingCount: 3))
        XCTAssertTrue(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 15))
        XCTAssertFalse(LoomGlassTierLayoutPlan.shouldPoolTier(poolCount: 16))
    }
}
