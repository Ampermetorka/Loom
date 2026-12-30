import Foundation
import LoomCompiler
@testable import LoomCore
import XCTest

final class AccessibilityRulesTests: XCTestCase {
    func testWithheldAndNestedChildrenRoles() {
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("none", readsSensitive: true))
        XCTAssertTrue(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("sensitive", readsSensitive: true))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld("button", readsSensitive: false))
        XCTAssertFalse(LoomAccessibilityRole.isWithheld(nil, readsSensitive: false))

        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "groupWithChildren"))
        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "buttonWithChildren"))
        XCTAssertTrue(LoomAccessibilityRole.exposesNestedChildren(named: "tabGroup"))
        XCTAssertFalse(LoomAccessibilityRole.exposesNestedChildren(named: "group"))
        XCTAssertFalse(LoomAccessibilityRole.exposesNestedChildren(named: "button"))
    }
}
