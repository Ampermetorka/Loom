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

    func testPixelsStayExactlyAsTheFirstVersionDrewThem() throws {
        func effect(_ blur: Float, linear: Bool = false, source: Bool = true, _ shadows: [VectorShadow] = []) -> VectorEffect {
            var effect = VectorEffect()
            (effect.blur, effect.isLinear, effect.drawsSource, effect.shadows) = (blur, linear, source, shadows)
            return effect
        }
        let cases: [(String, VectorEffect, [UInt64])] = [
            ("blur1", effect(1), [0x77643fdbd4da0142, 0x063dab1e9dc41342]),
            ("blur3", effect(3), [0xd7a3f78b22f1960f, 0x00fdb0572a4f844c]),
            ("blur10 linear", effect(10, linear: true), [0x7c104b323aa1863d, 0xa7227e4f03f126ce]),
            ("blur2", effect(2), [0xf412de086e007fc1, 0x92235514f49c3466]),
            ("drop", effect(0, [shadow(3, 5, 4, 0x0000_00a0)]), [0x6036a97545700914, 0x6494c33dd4090e98]),
            ("figma", effect(1, [shadow(1, -4, 2, 0xff00_0066, solid: true, cutOut: true), shadow(0, 3, 1.5, 0xff00_00ff, inner: true, solid: true)]), [0x05d3ccf7dee36c13, 0xa9d24ad7f7d8ba8c]),
            ("two", effect(0, [shadow(6, 6, 20, 0x1020_30c0), shadow(-4, 2, 9, 0xffff_00ff, inner: true)]), [0xbb3dad49a1369e32, 0x7aed16b9695e5dc3]),
            ("fraction", effect(0, source: false, [shadow(-2.5, 7.25, 0.7, 0x0000_ff80)]), [0xc3f0a5873a6f0b43, 0x5346d87def02d21f]),
            ("big", effect(40, [shadow(2, 2, 60, 0x0000_00ff)]), [0x90375c137991b9e5, 0x29fdc696aa72d395]),
        ]
        var seed: UInt64 = 12345
        func next() -> UInt64 {
            seed = seed &* 6364136223846793005 &+ 1442695040888963407
            return seed >> 33
        }
        let width = 61, height = 47
        var image = [UInt8](repeating: 0, count: width * height * 4)
        for _ in 0..<max(3, width * height / 2000) {
            let x0 = Int(next()) % width, y0 = Int(next()) % height, w = 1 + Int(next()) % max(1, width / 3), h = 1 + Int(next()) % max(1, height / 3)
            let alpha = UInt8(40 + next() % 215), color = [UInt8(next() % 256), UInt8(next() % 256), UInt8(next() % 256)].map { min($0, alpha) }
            for y in y0..<min(height, y0 + h) {
                for x in x0..<min(width, x0 + w) {
                    let at = (y * width + x) * 4
                    (image[at], image[at + 1], image[at + 2], image[at + 3]) = (color[0], color[1], color[2], alpha)
                }
            }
        }
        for (name, effect, hashes) in cases {
            for (scale, hash) in zip([1.0, 2.5], hashes) {
                var p = try XCTUnwrap(VectorEffectPixels(bgra: image, width: width, height: height))
                p.apply(effect, at: CGAffineTransform(scaleX: scale, y: scale))
                let seen = p.bgra.reduce(14695981039346656037 as UInt64) { ($0 ^ UInt64($1)) &* 1099511628211 }
                XCTAssertEqual(seen, hash, "\(name) \(scale)")
            }
        }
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
