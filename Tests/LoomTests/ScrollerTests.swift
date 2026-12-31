@testable import LoomCore
import XCTest

final class ScrollerTests: XCTestCase {
    func testTheSizesOfTheBar() {
        XCTAssertEqual([LoomScroller.width, LoomScroller.hoverWidth, LoomScroller.inset], [3, 7, 2])
    }

    func testTheBarStaysASecondAndThenFades() {
        XCTAssertEqual(LoomScroller.strength(after: 0), 1)
        XCTAssertEqual(LoomScroller.strength(after: 1), 1)
        XCTAssertEqual(LoomScroller.strength(after: 1.15), 0.5, accuracy: 0.001)
        XCTAssertEqual(LoomScroller.strength(after: 2), 0)
    }

    func testAWideSkinnedKnobSitsInsideItsInset() throws {
        let style = LoomScrollIndicator.Style(width: 14, radius: 2, inset: 4, day: nil, night: nil, hoverWidth: 16)
        let track = try XCTUnwrap(LoomScrollTrack(width: 200, height: 200, contentHeight: 1000, scrollerInsets: (12, 16), chromeInsets: (0, 0), style: style))
        XCTAssertEqual(track.rect(at: 0, expanded: false, scale: 2).minX, 182)
    }
}
