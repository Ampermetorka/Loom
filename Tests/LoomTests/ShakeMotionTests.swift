import LoomCore
import XCTest

final class ShakeMotionTests: XCTestCase {
    func testAShakeSwingsFourTimesAndEndsInPlace() {
        XCTAssertEqual(LoomShakeMotion.duration, 0.32, accuracy: 1e-9)
        for swing in 0..<4 {
            let start = Double(swing) * 0.08
            XCTAssertEqual(LoomShakeMotion.offset(at: start + 0.02), 0, accuracy: 1e-6)
            XCTAssertEqual(LoomShakeMotion.offset(at: start + 0.04), 3, accuracy: 1e-6)
            XCTAssertEqual(LoomShakeMotion.offset(at: start + 0.06), 0, accuracy: 1e-6)
        }
        XCTAssertEqual(LoomShakeMotion.offset(at: 0), -3)
        XCTAssertEqual([-1, 0.32, 5].map(LoomShakeMotion.offset), [0, 0, 0])
    }

    func testADigitGrowsPastItsSizeAndRests() {
        let first = LoomCodeDigitMotion.entering(at: 0)
        XCTAssertEqual([first.rise, first.opacity], [5, 0])
        XCTAssertEqual(first.scale, 0.1, accuracy: 1e-9)
        XCTAssertGreaterThan(stride(from: 0, to: 0.2, by: 0.01).map { LoomCodeDigitMotion.entering(at: $0).scale }.max() ?? 0, 1)
        XCTAssertEqual(LoomCodeDigitMotion.entering(at: 0.199).scale, 1, accuracy: 0.002)
        let last = LoomCodeDigitMotion.entering(at: 0.2)
        XCTAssertEqual([last.rise, last.scale, last.opacity], [0, 1, 1])
    }

    func testALeavingDigitShrinksFromItsOpacity() {
        XCTAssertEqual(LoomCodeDigitMotion.leaving(at: 0, from: 0.5).opacity, 0.5)
        let last = LoomCodeDigitMotion.leaving(at: 0.2, from: 0.5)
        XCTAssertEqual(last.scale, 0.01, accuracy: 1e-9)
        XCTAssertEqual(last.opacity, 0)
    }
}
