import Foundation
@testable import LoomUI
import XCTest

final class TextInteractionRulesTests: XCTestCase {
    func testARangeStaysInsideItsText() {
        let range = NSRange(location: 5, length: 3)
        XCTAssertTrue(LoomTextSelectionRules.holds(range, length: 8))
        XCTAssertFalse(LoomTextSelectionRules.holds(range, length: 7))
        XCTAssertFalse(LoomTextSelectionRules.holds(LoomTextSelectionRules.none, length: 7))
    }
}
