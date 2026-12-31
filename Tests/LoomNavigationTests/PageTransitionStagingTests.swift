import CLoomBridge
import Foundation
import LoomCore
@testable import LoomNavigation
import XCTest

final class PageTransitionStagingTests: XCTestCase {
    private func scroll(_ phase: LoomEventPhase, _ deltaX: CGFloat, deltaY: CGFloat = 0, at time: TimeInterval = 0) -> LoomSwipeTracker.Scroll {
        .init(phase: phase, deltaX: deltaX, deltaY: deltaY, time: time)
    }

    func testASwipeStartsOnlyWithAHorizontalFirstEvent() {
        XCTAssertNil(LoomSwipeTracker(scroll(.changed, 5), inverted: true, rightToLeft: false))
        XCTAssertNil(LoomSwipeTracker(scroll(.began, 5, deltaY: 1), inverted: true, rightToLeft: false))
        XCTAssertNil(LoomSwipeTracker(scroll([.began, .changed], 5), inverted: true, rightToLeft: false))
        XCTAssertEqual(LoomSwipeTracker(scroll(.began, 5), inverted: true, rightToLeft: false)?.direction, .back)
        XCTAssertEqual(LoomSwipeTracker(scroll(.began, 5), inverted: true, rightToLeft: true)?.direction, .forward)
    }

    func testEachPhaseMovesEndsOrIgnoresTheSwipe() throws {
        let start = try XCTUnwrap(LoomSwipeTracker(scroll(.began, 5), inverted: true, rightToLeft: false))
        func next(_ swipe: LoomSwipeTracker, _ scroll: LoomSwipeTracker.Scroll?, flings: Bool = false) -> LoomSwipeTracker? {
            swipe.advanced(by: scroll, inverted: true, rightToLeft: false, width: 100, flings: flings)
        }
        let first = try XCTUnwrap(next(start, scroll(.changed, 10, at: 0.01)))
        XCTAssertEqual(first.phase, .changed)
        XCTAssertEqual(first.distance, 0)
        let moved = try XCTUnwrap(next(first, scroll(.changed, 40, at: 0.02)))
        XCTAssertEqual(moved.distance, 40)
        XCTAssertEqual(next(moved, scroll(.ended, 0, at: 0.03))?.phase, .committed)
        XCTAssertEqual(next(moved, scroll(.cancelled, 0, at: 0.03), flings: true)?.phase, .cancelled)
        XCTAssertEqual(next(first, scroll(.ended, 0, at: 0.03))?.phase, .cancelled)
        XCTAssertEqual(next(moved, nil)?.phase, .cancelled)
        XCTAssertEqual(next(moved, nil)?.distance, 40)
        XCTAssertNil(next(moved, scroll(.stationary, 0)))
        XCTAssertNil(next(moved, scroll(.began, 5)))
        XCTAssertNil(next(moved, scroll([], 5)))
    }
}
