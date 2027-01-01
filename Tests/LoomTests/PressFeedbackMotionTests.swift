import LoomCore
import XCTest

final class PressFeedbackMotionTests: XCTestCase {
    func testRippleEligibility() throws {
        let explicit = try root(#"Button("Go") { }.ripple(.accent)"#)
        XCTAssertNotNil(LoomPressFeedback.rippleColor(of: explicit))
        let fallback = try root(#"Button("Go") { }"#)
        XCTAssertNil(LoomPressFeedback.rippleColor(of: fallback, defaultFeedback: false))
        XCTAssertEqual(LoomPressFeedback.rippleColor(of: fallback, defaultFeedback: true), .token("track"))
        let disabled = try root(#"Button("Go") { }.ripple(.accent).disabled(true)"#)
        XCTAssertNil(LoomPressFeedback.rippleColor(of: disabled, defaultFeedback: true))
        let toggle = try root("state on = false\nToggle($on).ripple(.accent)")
        XCTAssertNil(LoomPressFeedback.rippleColor(of: toggle, defaultFeedback: true))
    }
}
