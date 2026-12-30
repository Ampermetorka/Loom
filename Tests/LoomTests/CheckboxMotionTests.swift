import Foundation
import LoomCore
import XCTest

final class CheckboxMotionTests: XCTestCase {
    private static let testSpring = LoomSpringCurve(omega: 38, damping: 0.65)

    func testFadeCurveAndMovingWindow() {
        let curve = LoomCheckboxMotionPlan.fadeCurve
        XCTAssertEqual(curve.kind, .timing("easeOut"))
        XCTAssertEqual(curve.duration, LoomCheckboxMotionPlan.fadeDuration, accuracy: 1e-9)
        XCTAssertEqual(curve.delay, 0, accuracy: 1e-9)
        XCTAssertEqual(curve.progress(at: 0), 0, accuracy: 1e-9)
        XCTAssertGreaterThan(curve.progress(at: 0.1), 0.5)
        XCTAssertLessThan(curve.progress(at: 0.1), 1)
        XCTAssertEqual(curve.progress(at: LoomCheckboxMotionPlan.fadeDuration), 1, accuracy: 1e-9)

        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: -0.05))
        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: 0))
        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: 0.199))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: 0.2))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: 0.25))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: false, elapsed: .infinity))

        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: -0.05))
        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: 0.2))
        XCTAssertTrue(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: 0.299))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: 0.3))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: .infinity))
        XCTAssertFalse(LoomCheckboxMotionPlan.isMoving(isOn: true, elapsed: .nan))
    }

    func testPoseTransitionsAndInterruption() {
        let spring = Self.testSpring
        let hidden = Double(LoomCheckboxMotionPlan.hiddenScale)

        let negative = LoomCheckboxMotionPlan.pose(from: (0, hidden), isOn: true, elapsed: -0.1, spring: spring)
        XCTAssertEqual(negative.opacity, 0, accuracy: 1e-9)
        XCTAssertEqual(negative.scale, hidden, accuracy: 1e-9)

        let startOn = LoomCheckboxMotionPlan.pose(from: (0, hidden), isOn: true, elapsed: 0, spring: spring)
        XCTAssertEqual(startOn.opacity, 0, accuracy: 1e-9)
        XCTAssertEqual(startOn.scale, hidden, accuracy: 1e-9)

        let midOn = LoomCheckboxMotionPlan.pose(from: (0, hidden), isOn: true, elapsed: 0.05, spring: spring)
        XCTAssertEqual(midOn.opacity, LoomCheckboxMotionPlan.fadeCurve.progress(at: 0.05), accuracy: 1e-9)
        XCTAssertEqual(midOn.scale, 1.0 + (hidden - 1.0) * spring.remaining(at: 0.05), accuracy: 1e-9)
        XCTAssertGreaterThan(midOn.opacity, 0)
        XCTAssertLessThan(midOn.opacity, 1)
        XCTAssertGreaterThan(midOn.scale, hidden)

        let fadeDone = LoomCheckboxMotionPlan.pose(from: (0, hidden), isOn: true, elapsed: 0.2, spring: spring)
        XCTAssertEqual(fadeDone.opacity, 1, accuracy: 1e-9)
        XCTAssertEqual(fadeDone.scale, 1.0 + (hidden - 1.0) * spring.remaining(at: 0.2), accuracy: 1e-9)

        let settledOn = LoomCheckboxMotionPlan.pose(from: (0, hidden), isOn: true, elapsed: 0.3, spring: spring)
        XCTAssertEqual(settledOn.opacity, 1, accuracy: 1e-9)
        XCTAssertEqual(settledOn.scale, 1, accuracy: 1e-9)

        let infiniteOn = LoomCheckboxMotionPlan.pose(from: (0, 0), isOn: true, elapsed: .infinity, spring: spring)
        XCTAssertEqual(infiniteOn.opacity, 1, accuracy: 1e-9)
        XCTAssertEqual(infiniteOn.scale, 1, accuracy: 1e-9)

        let startOff = LoomCheckboxMotionPlan.pose(from: (1, 1), isOn: false, elapsed: 0, spring: spring)
        XCTAssertEqual(startOff.opacity, 1, accuracy: 1e-9)
        XCTAssertEqual(startOff.scale, 1, accuracy: 1e-9)

        let midOff = LoomCheckboxMotionPlan.pose(from: (1, 1), isOn: false, elapsed: 0.1, spring: spring)
        XCTAssertEqual(midOff.opacity, 1 - LoomCheckboxMotionPlan.fadeCurve.progress(at: 0.1), accuracy: 1e-9)
        XCTAssertEqual(midOff.scale, hidden + (1.0 - hidden) * spring.remaining(at: 0.1), accuracy: 1e-9)

        let settledOff = LoomCheckboxMotionPlan.pose(from: (1, 1), isOn: false, elapsed: 0.3, spring: spring)
        XCTAssertEqual(settledOff.opacity, 0, accuracy: 1e-9)
        XCTAssertEqual(settledOff.scale, hidden, accuracy: 1e-9)

        let interruptedStart = LoomCheckboxMotionPlan.pose(from: midOn, isOn: false, elapsed: 0, spring: spring)
        XCTAssertEqual(interruptedStart.opacity, midOn.opacity, accuracy: 1e-9)
        XCTAssertEqual(interruptedStart.scale, midOn.scale, accuracy: 1e-9)

        let interruptedLater = LoomCheckboxMotionPlan.pose(from: midOn, isOn: false, elapsed: 0.05, spring: spring)
        XCTAssertEqual(interruptedLater.opacity, midOn.opacity * (1 - LoomCheckboxMotionPlan.fadeCurve.progress(at: 0.05)), accuracy: 1e-9)
        XCTAssertEqual(interruptedLater.scale, hidden + (midOn.scale - hidden) * spring.remaining(at: 0.05), accuracy: 1e-9)
        XCTAssertLessThan(interruptedLater.opacity, midOn.opacity)
        XCTAssertLessThan(interruptedLater.scale, midOn.scale)
    }
}
