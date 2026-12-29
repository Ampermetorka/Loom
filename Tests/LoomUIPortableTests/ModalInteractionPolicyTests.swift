import XCTest
@testable import LoomUI

final class ModalInteractionPolicyTests: XCTestCase {
    func testPreservingFocusIsPassive() {
        XCTAssertTrue(ModalTraits(options: .preserveFocus).passive)
        XCTAssertFalse(ModalTraits().passive)
    }
}
