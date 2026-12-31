import LoomCore
import LoomCoreAnimation
import XCTest

final class PortableTimingTests: XCTestCase {
    func testNamedCurvesMatchAnimationProgress() {
        for name in ["linear", "easeIn", "easeOut", "easeInOut", "default"] {
            let timing = LoomAnimationTiming(kind: .timing(name), duration: 1, delay: 0)
            let curve = LoomTimingCurve(.named(name))
            for x in [0.0, 0.000001, 0.31, 0.72, 0.999999, 1.0] {
                XCTAssertEqual(curve.value(at: x), timing.progress(at: x), accuracy: 1e-12, name)
            }
        }
    }

    func testUnknownTimingRetainsEachAPIsFallback() {
        let custom = LoomTimingCurve(.named("unknown"))
        XCTAssertEqual(custom.value(at: 0.3), 0.3)
        let timing = LoomAnimationTiming(kind: .timing("unknown"), duration: 1, delay: 0)
        XCTAssertEqual(timing.progress(at: 0.3), LoomTimingCurve(.named("default")).value(at: 0.3))
    }

    func testStrongDampingDoesNotLoseTheSlowRate() {
        XCTAssertEqual(LoomAnimationTiming.settling(mass: 1, stiffness: 1, damping: 1e10), 4)
        XCTAssertEqual(LoomAnimationTiming.settling(mass: 1, stiffness: 1e20, damping: 1e19), log(1000) / 10, accuracy: 1e-10)
    }
}
