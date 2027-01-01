import XCTest
@testable import LoomUI

final class AutomationActionPolicyTests: XCTestCase {
    func testTypeAndSelect() {
        XCTAssertTrue(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: false, disabled: false, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: true, isTextField: true, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: false, hasBindingOrChange: true))
        XCTAssertFalse(AutomationActionPolicy.canType(visible: true, disabled: false, isTextField: true, hasBindingOrChange: false))
        XCTAssertTrue(AutomationActionPolicy.canSelect(isSegments: true, disabled: false, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: false, disabled: false, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: true, disabled: true, busy: false))
        XCTAssertFalse(AutomationActionPolicy.canSelect(isSegments: true, disabled: false, busy: true))
    }
}
