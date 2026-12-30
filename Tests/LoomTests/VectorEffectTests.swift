import LoomGeometry
import XCTest
@testable import LoomCore

final class VectorEffectTests: XCTestCase {
    private func pixels(_ size: Int, _ color: [UInt8], _ inside: (Int, Int) -> Bool) throws -> VectorEffectPixels {
        try XCTUnwrap(VectorEffectPixels(bgra: (0..<size * size).flatMap { inside($0 % size, $0 / size) ? color : [0, 0, 0, 0] }, width: size, height: size))
    }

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
        var both = three
        both.blur = 1
        XCTAssertEqual([one, three, both, VectorEffect()].map(VectorEffectBudget.largestArea), [3_145_728, 3_145_728, 2_796_202, 3_145_728])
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

    func testApplyTransformsTheShadowAndKeepsPixelsOnFailure() throws {
        let width = 9, height = 12
        var image = [UInt8](repeating: 0, count: width * height * 4)
        image[3] = 255
        var p = try XCTUnwrap(VectorEffectPixels(bgra: image, width: width, height: height))
        var effect = VectorEffect()
        effect.drawsSource = false
        effect.shadows = [shadow(1, 2, 0, 0x0000_ffff)]
        let place = CGAffineTransform(a: 1, b: 2, c: 3, d: 4, tx: 5, ty: 6)
        p.apply(effect, at: place)
        let at = (10 * width + 7) * 4
        var expected = [UInt8](repeating: 0, count: image.count)
        expected[at] = 255
        expected[at + 3] = 255
        XCTAssertEqual(p.bgra, expected)
        effect.blur = -1
        p.apply(effect, at: place)
        XCTAssertEqual(p.bgra, expected)
    }

    func testExtremeValuesStayInside() throws {
        var effect = VectorEffect(), shadow = VectorShadow()
        (effect.blur, shadow.blur, shadow.dx, shadow.dy) = (1e4, 1e4, 9e5, -9e5)
        effect.shadows = [shadow]
        for place in [CGAffineTransform(scaleX: 1e6, y: 1e6), CGAffineTransform(scaleX: 0, y: 0), CGAffineTransform(a: .nan, b: 0, c: 0, d: 1, tx: 0, ty: 0)] {
            var p = try pixels(12, [255, 255, 255, 255]) { _, _ in true }
            p.apply(effect, at: place)
            XCTAssertEqual(p.bgra.count, 576)
        }
        XCTAssertNil(VectorEffectPixels(bgra: [], width: 0, height: 4))
        XCTAssertNil(VectorEffectPixels(bgra: [], width: 4, height: 0))
        let wide = [UInt8](repeating: 0, count: 16_385 * 4)
        XCTAssertNil(VectorEffectPixels(bgra: wide, width: 16_385, height: 1))
        XCTAssertNil(VectorEffectPixels(bgra: wide, width: 1, height: 16_385))
        XCTAssertNil(VectorEffectPixels(bgra: [0], width: 1, height: 1))
    }
}
