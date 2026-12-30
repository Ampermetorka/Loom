import LoomCore
import XCTest

final class FingerDragTests: XCTestCase {
    func testHostPointerButtonsFollowThePrimaryButton() {
        defer { LoomHostPointerButtons.followMouse(kind: 4, button: 0) }
        LoomHostPointerButtons.followMouse(kind: 1, button: 0)
        XCTAssertEqual(LoomHostPointerButtons.pressed, 1)
        LoomHostPointerButtons.followMouse(kind: 2, button: 0)
        XCTAssertEqual(LoomHostPointerButtons.pressed, 0)
        LoomHostPointerButtons.followMouse(kind: 1, button: 1)
        XCTAssertEqual(LoomHostPointerButtons.pressed, 2)
        LoomHostPointerButtons.followMouse(kind: 4, button: 0)
        XCTAssertEqual(LoomHostPointerButtons.pressed, 0)
    }
}
