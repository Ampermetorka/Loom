import XCTest
import LoomGeometry
@testable import LoomUI

final class ScrollGlideTimingTests: XCTestCase {
    func testRebaseActions() {
        var bounceChecks = 0
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: nil, newBounceTime: nil, oldRest: 100, newRest: 101, moved: 1, isBouncing: { bounceChecks += 1; return true }(), projectsLazyRows: false), .none)
        XCTAssertEqual(bounceChecks, 0)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 2.0, newBounceTime: 1.5, oldRest: 100, newRest: 100, moved: 0, isBouncing: true, projectsLazyRows: true), .releaseAfterImpact)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 2.0, newBounceTime: 1.5, oldRest: 100, newRest: 100, moved: 0, isBouncing: false, projectsLazyRows: true), .reissueAtEdge)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: 1.5, newBounceTime: 2.0, oldRest: 100, newRest: 100, moved: 0, isBouncing: false, projectsLazyRows: true), .invalidateEdge)
        XCTAssertEqual(LoomScrollGlideTimingPlan.rebaseAction(oldBounceTime: nil, newBounceTime: nil, oldRest: 100, newRest: 100.5, moved: 0.5, isBouncing: false, projectsLazyRows: false), .invalidateRebase)
    }
}
