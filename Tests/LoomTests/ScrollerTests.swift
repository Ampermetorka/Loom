@testable import LoomCore
import XCTest

final class ScrollerTests: XCTestCase {
    func testTheSizesOfTheBar() {
        XCTAssertEqual([LoomScroller.width, LoomScroller.hoverWidth, LoomScroller.inset], [3, 7, 2])
    }
}
