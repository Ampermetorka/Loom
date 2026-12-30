import LoomCompiler
@testable import LoomCore
import XCTest

final class AccessibilityActionTests: XCTestCase {
    func testOnlyATrustedDocumentHasAPressAction() throws {
        let action = try root("Rect().onAccessibilityPress { }")
        XCTAssertNotNil(action.accessibilityPressAction(trust: .app))
        XCTAssertNil(action.accessibilityPressAction(trust: .user))
        XCTAssertNil(action.accessibilityPressAction(trust: .untrusted))
    }
}
