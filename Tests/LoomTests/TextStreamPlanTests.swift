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
    func testTheTextShowsBehindASoftEdgeAfterTheOldOneHasGone() {
        let plan = plan(width: 100, start: 40)
        XCTAssertEqual(LoomTextStreamPlan.outgoing(at: 0), 1)
        XCTAssertEqual(LoomTextStreamPlan.outgoing(at: 0.12), 0)
        for elapsed in [0, 0.12] {
            XCTAssertEqual(plan.opacity(at: 40, elapsed: elapsed), 1)
            XCTAssertEqual(plan.opacity(at: 41, elapsed: elapsed), 0)
        }
        let middle = plan.wait + plan.duration / 2, shown = plan.visiblePrefix(at: middle)
        XCTAssertGreaterThan(shown, 40)
        XCTAssertLessThan(shown, 128)
        XCTAssertEqual(plan.opacity(at: shown + 13, elapsed: middle), 0.5, accuracy: 1e-9)
        XCTAssertEqual(plan.opacity(at: shown + 27, elapsed: middle), 0)
        XCTAssertTrue(plan.isRunning(at: middle))
        XCTAssertFalse(plan.isRunning(at: plan.wait + plan.duration))
        XCTAssertEqual(plan.visiblePrefix(at: plan.wait + plan.duration), 128)
    }

    func testAnInterruptedStreamKeepsItsEdge() {
        XCTAssertEqual(plan(width: 100, start: 50, interrupted: true).opacity(at: 63, elapsed: 0), 0.5, accuracy: 1e-9)
    }
}
