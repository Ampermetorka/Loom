import XCTest
@testable import LoomUI

final class ScrollFlightTimingTests: XCTestCase {
    #if !LOOM_PORTABLE
    func testCriticalSpringClampsMinimumDuration() throws {
        let clamped = try XCTUnwrap(ScrollLayer.flight(100, 0, 0.01, nil, 60) as? CASpringAnimation)
        let floor = try XCTUnwrap(ScrollLayer.flight(100, 0, 0.05, nil, 60) as? CASpringAnimation)
        XCTAssertEqual([clamped.mass, clamped.stiffness, clamped.damping, clamped.initialVelocity],
                       [floor.mass, floor.stiffness, floor.damping, floor.initialVelocity])
        let w = 9.23 / 0.05
        XCTAssertEqual(floor.mass, 1)
        XCTAssertEqual(floor.initialVelocity, 0)
        XCTAssertEqual(floor.stiffness, CGFloat(w * w), accuracy: 1e-4)
        XCTAssertEqual(floor.damping, CGFloat(2 * w), accuracy: 1e-4)

        let normal = try XCTUnwrap(ScrollLayer.flight(100, 0, 0.4, nil, 60) as? CASpringAnimation)
        let wn = 9.23 / 0.4
        XCTAssertEqual(normal.stiffness, CGFloat(wn * wn), accuracy: 1e-4)
        XCTAssertEqual(normal.damping, CGFloat(2 * wn), accuracy: 1e-4)
    }
    #endif
}
