import LoomCore
@testable import LoomUI
import XCTest

final class SegmentsArrangementTests: XCTestCase {
    func testLabelsSitInTheirSlots() {
        var state = LoomSegmentsState()
        state.layout.labelSizes = [CGSize(width: 40, height: 14), CGSize(width: 60, height: 14)]
        state.layout.bounds = CGRect(x: 0, y: 0, width: 300, height: 36)
        XCTAssertEqual(state.slots.count, 2)
        XCTAssertEqual(state.layout.labelSizes[1], CGSize(width: 60, height: 14))
        for (size, slot) in zip(state.layout.labelSizes, state.slots) {
            let frame = state.layout.labelFrame(size: size, slot: slot, scale: 2)
            XCTAssertEqual(frame.size, size)
            XCTAssertEqual(frame.midX, slot.midX, accuracy: 0.5)
            XCTAssertEqual(frame.midY, 18, accuracy: 0.5)
        }
    }
}
