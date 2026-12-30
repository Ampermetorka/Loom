import AppKit
import XCTest
import LoomNavigation

final class LoomSwipeTrackerTests: XCTestCase {
    func testPreloadedStackShowsOnlyTheFinalPageWithoutMotion() {
        let root = NSObject(), first = NSObject(), second = NSObject(), last = NSObject()
        let navigation = LoomNavigationController(root: root)
        navigation.push(second)
        navigation.push(contentsOf: []) { _ in XCTFail("An empty batch cannot change the display") }
        var displayed: [NSObject] = []
        let disabled = CATransaction.disableActions()
        navigation.push(contentsOf: [first, second, first, last]) { page in
            XCTAssertTrue(CATransaction.disableActions())
            XCTAssertEqual(navigation.screens, [root, second, first, last])
            displayed.append(page)
        }
        XCTAssertEqual(CATransaction.disableActions(), disabled)
        XCTAssertEqual(displayed, [last])
        XCTAssertTrue(navigation.pop() === last)
        XCTAssertTrue(navigation.pop() === first)
        XCTAssertTrue(navigation.pop() === second)
        XCTAssertNil(navigation.pop())
    }
}
