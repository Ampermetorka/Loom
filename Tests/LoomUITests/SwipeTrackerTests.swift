import AppKit
import XCTest
import LoomNavigation

final class LoomSwipeTrackerTests: XCTestCase {
    func testOnlyAnActiveHorizontalAncestorConsumesTheSwipe() {
        final class Item: LoomHorizontalScrollConsumer {
            var parent: Item?
            var enabled = false
            func consumesHorizontalScroll(atWindowPoint point: NSPoint) -> Bool { enabled && point.x > 0 }
        }
        let child = Item(), parent = Item()
        child.parent = parent
        parent.enabled = true
        XCTAssertTrue(LoomSwipeTracker.isConsumed(at: CGPoint(x: 1, y: 0), startingAt: child, parent: \.parent))
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: .zero, startingAt: child, parent: \.parent))
        XCTAssertFalse(LoomSwipeTracker.isConsumed(at: .zero, startingAt: parent.parent, parent: \.parent))
    }
}
