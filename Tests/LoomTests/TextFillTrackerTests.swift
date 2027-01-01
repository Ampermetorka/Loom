import XCTest
@testable import LoomGeometry

final class TextFillTrackerTests: XCTestCase {
    func testDisabledTrackerAlwaysReturnsFalse() {
        var tracker = LoomTextFillTracker(onEmptyCanvas: false)
        XCTAssertFalse(tracker.isTracking)
        XCTAssertFalse(tracker.takeEmpty(CGRect(x: 0, y: 0, width: 10, height: 10)))
    }

    func testDisjointAndOverlappingRects() {
        var tracker = LoomTextFillTracker(onEmptyCanvas: true)
        XCTAssertTrue(tracker.takeEmpty(CGRect(x: 0, y: 0, width: 10, height: 10)))
        XCTAssertTrue(tracker.takeEmpty(CGRect(x: 20, y: 0, width: 10, height: 10)))
        XCTAssertFalse(tracker.takeEmpty(CGRect(x: 5, y: 5, width: 10, height: 10)))
        tracker.note(CGRect(x: 100, y: 0, width: 10, height: 10))
        XCTAssertFalse(tracker.takeEmpty(CGRect(x: 105, y: 0, width: 10, height: 10)))
        XCTAssertTrue(tracker.takeEmpty(CGRect(x: 30, y: 0, width: 10, height: 10)))
        XCTAssertTrue(tracker.takeEmpty(CGRect(x: 102, y: 2, width: 0, height: 4)))
        XCTAssertTrue(tracker.isTracking)
    }

    func testDisablesTrackingAfterTrackedLimit() {
        var tracker = LoomTextFillTracker(onEmptyCanvas: true)
        for index in 0 ..< LoomTextFillTracker.trackedLimit {
            XCTAssertTrue(tracker.takeEmpty(CGRect(x: Double(index * 10), y: 0, width: 5, height: 5)))
        }
        XCTAssertFalse(tracker.takeEmpty(CGRect(x: 10_000, y: 0, width: 5, height: 5)))
        XCTAssertFalse(tracker.isTracking)
    }
}
