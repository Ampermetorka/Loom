import LoomCore
import LoomCoreAnimation
@testable import LoomNavigation
import XCTest

final class PortableNavigationTests: XCTestCase {
    func testMovingAnExistingScreenAndReplacingAboveRoot() {
        final class Screen {}
        let root = Screen(), first = Screen(), last = Screen()
        let stack = LoomNavigationController(root: root)
        XCTAssertNil(stack.pop())
        stack.insert(first, at: 1)
        stack.insert(last, at: 2)
        stack.insert(first, at: 3)
        XCTAssertEqual(stack.screens.count, 3)
        XCTAssertTrue(stack.screens[1] === last)
        let removed = stack.replace(with: first, above: root)
        XCTAssertEqual(removed.count, 1)
        XCTAssertTrue(removed.first === last)
        XCTAssertFalse(stack.remove(last))
        XCTAssertTrue(stack.truncate(to: 1).first === first)
        XCTAssertTrue(stack.screens.first === root)
    }

    func testInsetSlotShiftAndInteractivePop() {
        let geometry = LoomStageGeometry(width: 600, slotLeading: 120, slotTrailing: 30)
        XCTAssertEqual(geometry.slotWidth, 450)
        XCTAssertEqual(geometry.scaled(0.5), 0.6, accuracy: 0.00001)
        let push = LoomTransitionPlan(isPush: true, geometry: geometry, incoming: .init(), outgoing: .init(),
                                      outgoingX: 0, interactiveX: nil, shift: 80)
        XCTAssertEqual(push.outgoingTo, -80)
        let pop = LoomTransitionPlan(isPush: false, geometry: geometry, incoming: .init(insetLeft: 8), outgoing: .init(),
                                     outgoingX: 90, interactiveX: -50, shift: nil)
        XCTAssertEqual(pop, .init(incomingFrom: -50, incomingTo: 8, outgoingFrom: 90, outgoingTo: 600))
        XCTAssertEqual(NavigationLayout.pageX(8, width: 450, in: 600, rightToLeft: true), 142)
    }

    func testSwipeUsesTheSameDepthAsRetreat() {
        let start = NavigationLayout.retreat(width: 450, fullSlide: false, shift: nil)
        XCTAssertEqual(start, -150)
        let swipe = NavigationLayout.swipePosition(delta: 90, width: 600, activeX: 8, previousX: start, fullSlide: false)
        XCTAssertEqual(swipe.position, 98)
        XCTAssertEqual(swipe.previous, -120)
        XCTAssertEqual(swipe.opacity, 0.7, accuracy: 0.00001)
    }

    func testLensFieldAndSpringPlayback() {
        let layout = LoomGlassLensLayout(frame: .init(x: 4, y: 8, width: 60, height: 20), progress: 0.5,
                                         canvasSize: .init(width: 100, height: 80), scale: 2,
                                         renderOutset: LoomGlassLensFilterConfiguration.renderOutset)
        XCTAssertEqual(layout.fieldBounds.width, 124)
        XCTAssertEqual(layout.cornerRadius, 10)
        XCTAssertEqual(layout.contentDisplacement, -2)
        let plan = NavigationLayout.spring(duration: 0.25)
        XCTAssertEqual(plan.speed, 2)
        XCTAssertEqual(plan.stiffness, 1000)
        XCTAssertEqual(plan.damping, 500)
        XCTAssertEqual(plan.curve, "linear")
    }
}
