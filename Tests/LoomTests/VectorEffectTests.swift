import LoomGeometry
import XCTest
@testable import LoomCore

final class VectorEffectTests: XCTestCase {
    func testTheBudgetCountsTheWorkOfEveryEffect() {
        var one = VectorEffect(), three = VectorEffect()
        one.blur = 1e4
        three.shadows = [VectorShadow(), VectorShadow()]
        var budget = VectorEffectBudget(left: 1000)
        XCTAssertTrue(budget.spend(three, width: 10, height: 20))
        XCTAssertEqual(budget.left, 400)
        XCTAssertFalse(budget.spend(three, width: 10, height: 20))
        XCTAssertEqual(budget.left, 400)
        XCTAssertTrue(budget.spend(one, width: 10, height: 10))
        XCTAssertEqual(budget.left, 0)
        XCTAssertFalse(budget.spend(one, width: 1, height: 1))
        var shared = VectorEffectBudget(left: 1000)
        XCTAssertFalse(shared.spend(one, width: 1, height: 1, picture: 16_000))
        XCTAssertTrue(shared.spend(one, width: 10, height: 10, picture: 8000))
        XCTAssertEqual(shared.left, 100)
        for side in [0, -1, Int.max] { XCTAssertFalse(budget.spend(one, width: side, height: side)) }
        var whole = VectorEffectBudget(), painted = 0
        while whole.spend(three, width: 1024, height: 1024) { painted += 1 }
        XCTAssertEqual(painted, 5)
        var large = VectorEffectBudget()
        XCTAssertEqual(VectorEffectBudget.largestGroup, 3_145_728)
        XCTAssertFalse(large.spend(one, width: 2048, height: 1537))
        XCTAssertTrue(large.spend(one, width: 2048, height: 1536))
        XCTAssertFalse(large.spend(one, width: 2048, height: 1536))
    }

    func testTheReachEndsWithTheLargestBlur() {
        var effect = VectorEffect(), shadow = VectorShadow()
        (shadow.dx, shadow.dy, shadow.blur) = (3, 4, 2)
        (effect.blur, effect.shadows) = (1, [shadow])
        XCTAssertEqual(effect.reach(at: CGAffineTransform(scaleX: 2, y: 2)), 26)
        XCTAssertEqual(effect.reach(at: CGAffineTransform(scaleX: 4, y: 0.25)), 21)
        (effect.blur, effect.shadows) = (1e4, [])
        XCTAssertEqual(effect.reach(at: CGAffineTransform(scaleX: 100, y: 100)), 768)
        XCTAssertEqual(VectorEffect.scale(of: CGAffineTransform(a: .nan, b: 0, c: 0, d: 1, tx: 0, ty: 0)), 0)
    }
}
