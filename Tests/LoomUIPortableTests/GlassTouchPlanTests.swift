import XCTest
import LoomCompiler
import LoomCore
@testable import LoomUI

final class GlassTouchPlanTests: XCTestCase {
    func testOnlyAnEnabledGlassAnswersAPress() throws {
        let runtime = LoomTestPage(document: try LoomCompiler.compile("""
        ZStack {
            ZStack { Rect().id("in glass") }.glass(radius: 8, interactive: true).id("glass")
            ZStack { Rect().disabled(true).id("off in glass") }.glass(radius: 8, interactive: true)
            ZStack { Rect().id("in off glass") }.glass(radius: 8, interactive: true).disabled(true).id("off glass")
            ZStack { ZStack {}.glass(radius: 8, interactive: true, ancestorPress: true).id("follower") }.id("around follower")
            ZStack { ZStack {}.glass(radius: 8, interactive: true, ancestorPress: true).disabled(true) }.id("around off follower")
            ZStack { ZStack {}.glass(radius: 8, interactive: true) }.id("around glass")
            ZStack { Rect().id("in still glass") }.glass(radius: 8).id("still glass")
            Rect().disabled(true).id("off")
        }
        """))
        var answers: [String: String] = [:]
        runtime.root.forEachDescendant { e in
            guard !e.style.id.isEmpty else { return }
            switch LoomGlassTouchPlan.answer(to: e) {
            case let .glass(glass): answers[e.style.id] = glass.style.id
            case .outside: answers[e.style.id] = "outside"
            case .nobody: answers[e.style.id] = "nobody"
            }
        }
        XCTAssertEqual(answers, [
            "glass": "glass", "in glass": "glass", "off in glass": "nobody", "off glass": "nobody", "in off glass": "nobody",
            "follower": "follower", "around follower": "follower", "around off follower": "nobody",
            "around glass": "outside", "still glass": "outside", "in still glass": "outside", "off": "nobody"
        ])
    }

    func testStretchIdentityWhenNotTracking() {
        XCTAssertEqual(LoomGlassTouchPlan.stretch(size: CGSize(width: 100, height: 40), tracking: false, delta: CGPoint(x: 20, y: 10)), .identity)
    }

    func testAStretchScalesAroundTheCenterAndThenMoves() {
        XCTAssertTrue(LoomGlassStretch.identity.transform.isIdentity)
        let moved = LoomGlassStretch(scaleX: 1.5, scaleY: 0.5, tx: 7, ty: -3).transform
        XCTAssertEqual([moved.m11, moved.m22, moved.m33, moved.m41, moved.m42, moved.m12, moved.m21], [1.5, 0.5, 1, 7, -3, 0, 0])
    }
}
