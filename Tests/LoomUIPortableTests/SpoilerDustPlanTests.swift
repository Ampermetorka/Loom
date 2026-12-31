import Foundation
import LoomCore
import XCTest

final class SpoilerDustPlanTests: XCTestCase {
    func testSpeckleInterleavesGrayAndAlphaIntoThirtyTwoBytes() {
        let pixels = SpoilerDustPlan.specklePixels()
        XCTAssertEqual(pixels.count, 32)
        XCTAssertEqual(pixels[0], 255)
        XCTAssertEqual(pixels[1], 73)
        XCTAssertEqual(pixels[2], 254)
        XCTAssertEqual(pixels[3], 230)
        XCTAssertEqual(pixels[30], 255)
        XCTAssertEqual(pixels[31], 74)
    }

    func testFreezeStepReadsResumeTimeOnlyAfterLayerTimingReset() {
        var speed: Float = 1
        var timeOffset: Double = 0
        var beginTime: Double = 0
        func convertTime(_ mediaTime: Double) -> Double {
            (mediaTime - beginTime) * Double(speed) + timeOffset
        }

        XCTAssertNil(SpoilerDustPlan.freezeStep(frozen: false, currentlyFrozen: false, currentLocalTime: convertTime(10), currentOffset: timeOffset))

        let pause = SpoilerDustPlan.freezeStep(frozen: true, currentlyFrozen: speed == 0, currentLocalTime: convertTime(12.5), currentOffset: timeOffset)
        XCTAssertEqual(pause, .pause(speed: 0, timeOffset: 12.5))
        if case let .pause(nextSpeed, nextOffset)? = pause {
            speed = nextSpeed
            timeOffset = nextOffset
        }
        XCTAssertEqual(convertTime(20.0), 12.5, accuracy: 0.0001)
        XCTAssertNil(SpoilerDustPlan.freezeStep(frozen: true, currentlyFrozen: speed == 0, currentLocalTime: convertTime(20.0), currentOffset: timeOffset))

        var sampledWhileFrozen = false
        let resume = SpoilerDustPlan.freezeStep(
            frozen: false,
            currentlyFrozen: speed == 0,
            currentLocalTime: {
                sampledWhileFrozen = true
                return convertTime(20.0)
            }(),
            currentOffset: timeOffset
        )
        XCTAssertFalse(sampledWhileFrozen)
        XCTAssertEqual(resume, .resetBeforeResume(pausedOffset: 12.5, speed: 1, timeOffset: 0, beginTime: 0))
        if case let .resetBeforeResume(paused, nextSpeed, nextOffset, resetBegin)? = resume {
            speed = nextSpeed
            timeOffset = nextOffset
            beginTime = resetBegin
            beginTime = SpoilerDustPlan.resumedBeginTime(localTimeAfterReset: convertTime(20.0), pausedOffset: paused)
        }
        XCTAssertEqual(beginTime, 7.5, accuracy: 0.0001)
        XCTAssertEqual(convertTime(20.0), 12.5, accuracy: 0.0001)
        XCTAssertEqual(convertTime(21.0), 13.5, accuracy: 0.0001)
    }
}
