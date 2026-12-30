import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class AccessibilityRulesTests: XCTestCase {
    func testWithheldRoles() {
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("none", readsSensitive: true))
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: true))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("button", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld(nil, readsSensitive: false))
    }
}
