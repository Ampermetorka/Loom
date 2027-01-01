import LoomCore
import LoomCoreAnimation
import XCTest

final class MotionLimitsTests: XCTestCase {
    private func frames(duration: Double = 60, repeats: Float = 1000, delay: Double = 30, settle: Double = 40) -> LoomKeyframes {
        var made = LoomKeyframes(values: ["opacity": [1, 0]], duration: duration, repeatCount: repeats, autoreverse: false, delay: delay, timing: .named("linear"))
        made.settle = settle
        return made
    }

    func testTheTrustDecidesTheLimits() {
        XCTAssertEqual(LoomMotionLimits.of(.untrusted), LoomMotionLimits(duration: 10, repeats: 100))
        XCTAssertEqual(LoomMotionLimits.of(.user), LoomMotionLimits(duration: 600, repeats: .infinity))
        XCTAssertEqual(LoomMotionLimits.of(.app), LoomMotionLimits.trusted)
        XCTAssertEqual([LoomLimits.of(.untrusted).duration, LoomLimits.of(.app).duration], [10, 600])
        XCTAssertEqual([LoomLimits.of(.untrusted).repeats, LoomLimits.of(.app).repeats], [100, .infinity])
        XCTAssertEqual(LoomLimits.of(.user), LoomLimits.of(.app))
    }

    func testAnUntrustedTimelineStopsAtTenSecondsAndAHundredRepeats() {
        let limited = LoomMotionLimits.untrusted.limited(frames())
        XCTAssertEqual(limited.duration, 10)
        XCTAssertEqual(limited.repeatCount, 100)
        XCTAssertEqual(limited.delay, 10)
        XCTAssertEqual(limited.settle, 10)
        XCTAssertEqual(limited.values, frames().values, "only the times are cut")
    }

    func testATimelineWithinTheLimitsIsNotChanged() {
        let own = frames(duration: 2, repeats: 3, delay: 0.5, settle: 0.25)
        XCTAssertEqual(LoomMotionLimits.untrusted.limited(own), own)
        XCTAssertEqual(LoomMotionLimits.trusted.limited(frames(duration: 500, repeats: .infinity, delay: 100, settle: 5)).repeatCount, .infinity)
        XCTAssertEqual(LoomMotionLimits.trusted.limited(frames(duration: 1000)).duration, 600)
    }
}
