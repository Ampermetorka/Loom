import Foundation
import LoomCore
import XCTest

final class TextStreamPlanTests: XCTestCase {
    private let outset = CGSize(width: 2, height: 3)

    private func plan(width: CGFloat, start: CGFloat = 0, interrupted: Bool = false) -> LoomTextStreamPlan {
        LoomTextStreamPlan(size: CGSize(width: width, height: 20), outset: outset, start: start, interrupted: interrupted)
    }

    func testTheCoverHidesTheTextUntilTheSoftEdgeHasPassedIt() {
        let plan = plan(width: 100, start: 40)
        XCTAssertEqual(plan.cover, CGRect(x: -2, y: -3, width: 156, height: 26))
        XCTAssertEqual(plan.solid, CGRect(x: 0, y: 0, width: 130, height: 26))
        XCTAssertEqual(plan.edge, CGRect(x: 130, y: 0, width: 26, height: 26))
        XCTAssertEqual(plan.edge.maxX, plan.cover.width)
        XCTAssertEqual([plan.from, plan.to], [42, 130])
    }

    func testAShortTextIsNotTooFastAndALongOneNotTooSlow() {
        XCTAssertEqual(plan(width: 10).duration, 0.22)
        XCTAssertEqual(plan(width: 98).duration, 0.3, accuracy: 1e-9)
        XCTAssertEqual(plan(width: 900).duration, 0.5)
    }

    func testAnInterruptedStreamGoesOnAtOnceFromWhereItWas() {
        let plan = plan(width: 100, start: LoomTextStreamPlan.visiblePrefix(shown: 62, outset: outset), interrupted: true)
        XCTAssertEqual(plan.wait, 0)
        XCTAssertEqual(plan.from, 62)
        XCTAssertGreaterThan(self.plan(width: 100).wait, 0)
    }

    func testThePrefixStaysInsideTheText() {
        XCTAssertEqual(LoomTextStreamPlan.advance(line: 4, caret: 30, width: 100), 34)
        XCTAssertEqual(LoomTextStreamPlan.advance(line: -40, caret: 30, width: 100), 0)
        XCTAssertEqual(LoomTextStreamPlan.advance(line: 4, caret: 300, width: 100), 100)
        XCTAssertEqual(LoomTextStreamPlan.suffix(of: CGSize(width: 100, height: 20), from: 34, outset: outset), CGRect(x: 34, y: -3, width: 68, height: 26))
    }

    func testTransitionSharesPrefixInterruptionAndOutgoingSuffixRules() {
        let size = CGSize(width: 100, height: 20)
        let fresh = LoomTextStreamPlan.Transition(old: "hello world", new: "hello friend", aligned: true, hasRightToLeft: false,
                                                  oldSize: size, newSize: size, oldOutset: outset, newOutset: outset, interrupted: nil) { _, prefix in (4, CGFloat(prefix * 6)) }
        XCTAssertEqual(fresh.plan.start, 40)
        XCTAssertEqual(fresh.outgoingSuffix, CGRect(x: 40, y: -3, width: 62, height: 26))
        let interrupted = LoomTextStreamPlan.Transition(old: "hello world", new: "hello friend", aligned: true, hasRightToLeft: false,
                                                        oldSize: size, newSize: size, oldOutset: outset, newOutset: outset, interrupted: 25) { _, prefix in (4, CGFloat(prefix * 6)) }
        XCTAssertEqual(interrupted.plan.start, 25)
        XCTAssertNil(interrupted.outgoingSuffix)
        let rtl = LoomTextStreamPlan.Transition(old: "hello world", new: "hello friend", aligned: true, hasRightToLeft: true,
                                                oldSize: size, newSize: size, oldOutset: outset, newOutset: outset, interrupted: nil) { _, prefix in (4, CGFloat(prefix * 6)) }
        XCTAssertEqual(rtl.plan.start, -2)
        XCTAssertEqual(rtl.outgoingSuffix, CGRect(x: -2, y: -3, width: 104, height: 26))
    }
}
