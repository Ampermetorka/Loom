import XCTest
import LoomCore
@testable import LoomUI

final class ChromeLayoutPlanTests: XCTestCase {
    func testChromeLayoutPlanEvaluatesNavigationAndModalRules() {
        let bar = ContainerLayout.evaluate("navigationBar", [.bool(true), .string("close"), .string("Close"), .bool(true), .string("Profile"), .string("online"), .null])
        XCTAssertEqual(bar["back"], .record(["kind": .string("close"), "label": .string("Close")]))
        let plain = ContainerLayout.evaluate("navigationBar", [.bool(false), .string("back"), .string(""), .bool(false), .string("Profile"), .string("online"), .list([])])
        XCTAssertEqual(plain["title"], .string("Profile"))
        XCTAssertEqual(plain["actions"], .list([]))
        let rect = ContainerLayout.controller(CGRect(x: 4, y: 8, width: 620, height: 440), bar: 64, leading: 200)
        XCTAssertEqual(rect, CGRect(x: 4, y: 8, width: 420, height: 376))
        let locked = NavigationKeyRoute(locked: true, covered: true, depth: 2)
        XCTAssertTrue(locked.consumes)
        XCTAssertFalse(locked.forwards)
        XCTAssertEqual(NavigationTarget(.index, index: 1, depth: 3, locked: false, showsRoot: false), .screen(1))
    }
}
