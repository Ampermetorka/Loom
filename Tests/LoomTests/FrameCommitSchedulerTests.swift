import Foundation
import LoomCoreAnimation
import XCTest

final class FrameCommitSchedulerTests: XCTestCase {
    func testAnimationsEndWithTheirLastTrack() {
        func track(repeatCount: Double = 0, repeatDuration: Double = 0, autoreverses: Bool = false, speed: Double = 1, startTime: Double? = 10, duration: Double = 0.5) -> LoomAnimationTimingTrack {
            LoomAnimationTimingTrack(repeatCount: repeatCount, repeatDuration: repeatDuration, autoreverses: autoreverses, speed: speed, startTime: startTime, duration: duration)
        }
        XCTAssertEqual(LoomAnimationTimingTrack.end(of: [], now: 10), 10)
        XCTAssertEqual(LoomAnimationTimingTrack.end(of: [track(speed: 2, duration: 1), track(startTime: nil, duration: 0.25)], now: 10), 10.5)
        for endless in [track(repeatCount: 1), track(repeatDuration: 2), track(autoreverses: true), track(speed: 0)] {
            XCTAssertNil(LoomAnimationTimingTrack.end(of: [track(), endless], now: 10))
        }
    }
}
