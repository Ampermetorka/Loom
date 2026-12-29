import XCTest
@testable import LoomUI

final class ModalViewPlanTests: XCTestCase {
    func testModalRules() {
        XCTAssertEqual(LoomModalViewPlan.defaultCornerRadius, 20)
        XCTAssertEqual(LoomModalViewPlan.shadowBlurRadius, 20)
        XCTAssertEqual(LoomModalViewPlan.shadowAlpha, 0.3)
        XCTAssertEqual(LoomModalViewPlan.borderWidth(scale: 2), 0.5)
    }
}
