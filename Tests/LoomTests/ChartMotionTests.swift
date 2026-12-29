import XCTest
@testable import LoomCore

final class ChartMotionTests: XCTestCase {
    private let full = 0.0...1.0

    private func settled(left: ClosedRange<Double> = 0...10, right: ClosedRange<Double>? = nil, visible: [Bool] = [true, true]) -> ChartMotion {
        var motion = ChartMotion()
        motion.aimWeights(visible: visible)
        motion.aimScales(left: left, right: right)
        motion.settle()
        return motion
    }

    func testSettledStateDoesNotMove() {
        let motion = settled(right: 0...5)
        XCTAssertFalse(motion.isMoving(toward: full, pie: nil))
        XCTAssertEqual(motion.weights, [1, 1])
        XCTAssertEqual(motion.left, 0...10)
        XCTAssertEqual(motion.right, 0...5)
        XCTAssertNil(motion.range)
    }

    func testAdvanceEasesExponentiallyTowardTheTargets() {
        var motion = settled()
        motion.startRange(from: 0...0.5)
        motion.aimWeights(visible: [true, false])
        motion.aimScales(left: 0...20, right: nil)
        motion.advance(by: 0.02, toward: full, pie: nil)
        let factor = 1 - exp(-0.36)
        XCTAssertEqual(motion.range?.upperBound ?? 0, 0.5 + 0.5 * factor, accuracy: 1e-12)
        XCTAssertEqual(motion.weights[0], 1)
        XCTAssertEqual(motion.weights[1], 1 - factor, accuracy: 1e-12)
        XCTAssertEqual(motion.left.upperBound, 10 + 10 * factor, accuracy: 1e-12)
        XCTAssertTrue(motion.isMoving(toward: full, pie: nil))
    }

    func testElapsedTimeIsClamped() {
        var stalled = settled(), slow = settled(), backwards = settled(), fast = settled()
        stalled.aimScales(left: 0...20, right: nil)
        slow.aimScales(left: 0...20, right: nil)
        backwards.aimScales(left: 0...20, right: nil)
        fast.aimScales(left: 0...20, right: nil)
        stalled.advance(by: 3, toward: full, pie: nil)
        slow.advance(by: 0.05, toward: full, pie: nil)
        backwards.advance(by: -1, toward: full, pie: nil)
        fast.advance(by: 0.001, toward: full, pie: nil)
        XCTAssertEqual(stalled, slow)
        XCTAssertEqual(backwards, fast)
    }

    func testAdvanceReachesTheTargetsExactlyAndStops() {
        var motion = settled(right: 0...5)
        motion.startRange(from: 0.2...0.4)
        motion.aimWeights(visible: [false, true])
        motion.aimScales(left: -3...7, right: 2...9)
        var frames = 0
        while motion.isMoving(toward: full, pie: nil), frames < 200 {
            motion.advance(by: 1.0 / 60, toward: full, pie: nil)
            frames += 1
        }
        XCTAssertLessThan(frames, 60)
        XCTAssertNil(motion.range)
        XCTAssertEqual(motion.weights, [0, 1])
        XCTAssertEqual(motion.left, -3...7)
        XCTAssertEqual(motion.right, 2...9)
    }

    func testRightScaleAppearsAtItsTargetAndDisappearsAtOnce() {
        var motion = settled()
        motion.aimScales(left: 0...20, right: 1...3)
        motion.advance(by: 0.016, toward: full, pie: nil)
        XCTAssertEqual(motion.right, 1...3)
        motion.aimScales(left: 0...40, right: nil)
        motion.advance(by: 0.016, toward: full, pie: nil)
        XCTAssertNil(motion.right)
    }

    func testWeightsJumpWhenTheSeriesCountChanges() {
        var motion = settled()
        motion.aimWeights(visible: [true, false, true])
        XCTAssertEqual(motion.weights, [1, 0, 1])
        XCTAssertEqual(motion.targetWeights, [1, 0, 1])
    }

    func testPieSlicePopFollowsTheHoveredSlice() {
        var motion = settled()
        let rest = ChartMotion.PieHover(sliceCount: 3, slice: nil), hover = ChartMotion.PieHover(sliceCount: 3, slice: 1)
        motion.fitPie(to: rest)
        XCTAssertEqual(motion.piePop, [0, 0, 0])
        XCTAssertTrue(motion.isMoving(toward: full, pie: hover))
        XCTAssertFalse(motion.isMoving(toward: full, pie: nil))
        motion.advance(by: 0.02, toward: full, pie: hover)
        XCTAssertEqual(motion.piePop[1], 1 - exp(-0.36), accuracy: 1e-12)
        motion.fitPie(to: rest)
        XCTAssertGreaterThan(motion.piePop[1], 0)
        motion.fitPie(to: ChartMotion.PieHover(sliceCount: 2, slice: 0))
        XCTAssertEqual(motion.piePop, [1, 0])
    }

    func testSettlingWithoutAPieKeepsTheSlicePop() {
        var motion = settled()
        motion.snapPie(to: ChartMotion.PieHover(sliceCount: 2, slice: 1))
        motion.settle()
        XCTAssertEqual(motion.piePop, [0, 1])
        motion.settle(pie: ChartMotion.PieHover(sliceCount: 2, slice: nil))
        XCTAssertEqual(motion.piePop, [0, 0])
    }
}
