import XCTest
import LoomCore
@testable import LoomUI

final class PagingTests: XCTestCase {
    func testSectionPagesForwardVelocityAndClampTravel() {
        var pages = LoomSectionPages(count: 3, selected: 1)
        _ = pages.track(10, width: 200)
        XCTAssertEqual(pages.target(width: 200, velocity: 300), 0)
        _ = pages.track(-260, width: 200)
        XCTAssertEqual(pages.offset, -200)
    }

    func testACopiedGestureCanDeclineTheFirstMoveIndependently() {
        var gesture = LoomPaging()
        func move(_ state: inout LoomPaging, _ x: CGFloat, _ accepts: Bool) -> LoomPaging.Step {
            state.handle(InputEventStub(dx: x, phase: x == 0 ? .began : .changed, at: 1), inverted: true) { _ in accepts }.step
        }
        XCTAssertEqual(move(&gesture, 0, false), .none)
        var other = gesture
        XCTAssertEqual(move(&gesture, 12, true), .begin(12))
        XCTAssertEqual(move(&other, 12, false), .none)
        XCTAssertEqual(move(&gesture, 3, false), .track(3))
        XCTAssertFalse(other.isPaging)
    }

    func testAHorizontalSwipePagesAndSwallowsItsMomentum() {
        var paging = LoomPaging()
        var step = paging.handle(InputEventStub(dx: -12, dy: 2, phase: .began, at: 1), inverted: false) { $0 > 0 }
        guard case .begin(let begun) = step.step else { return XCTFail("\(step)") }
        XCTAssertTrue(step.consumed)
        XCTAssertEqual(begun, 12)
        XCTAssertTrue(paging.isPaging)
        step = paging.handle(InputEventStub(dx: -8, phase: .changed, at: 1.05), inverted: false) { _ in false }
        guard case .track(let delta) = step.step else { return XCTFail("\(step)") }
        XCTAssertEqual(delta, 8)
        step = paging.handle(InputEventStub(phase: .ended, at: 1.08), inverted: false) { _ in false }
        guard case .release(let velocity, _) = step.step else { return XCTFail("\(step)") }
        XCTAssertEqual(velocity, 250, accuracy: 0.001)
        XCTAssertTrue(paging.handle(InputEventStub(dx: -5, momentum: .changed), inverted: false) { _ in true }.consumed)
        XCTAssertTrue(paging.handle(InputEventStub(momentum: .ended), inverted: false) { _ in true }.consumed)
        XCTAssertFalse(paging.handle(InputEventStub(dx: -5, momentum: .changed), inverted: false) { _ in true }.consumed)
    }

    func testAVerticalGestureIsLeftToTheScroll() {
        var paging = LoomPaging()
        XCTAssertFalse(paging.handle(InputEventStub(dx: 1, dy: 9, phase: .began), inverted: false) { _ in true }.consumed)
        XCTAssertFalse(paging.handle(InputEventStub(dx: 90, phase: .changed), inverted: false) { _ in true }.consumed)
        XCTAssertFalse(paging.isPaging)
    }

    func testInvertedInputFlipsTheDelta() {
        var paging = LoomPaging()
        let step = paging.handle(InputEventStub(dx: 12, phase: .began), inverted: true) { $0 > 0 }
        guard case .begin(let delta) = step.step else { return XCTFail("\(step)") }
        XCTAssertEqual(delta, 12)
    }
}
