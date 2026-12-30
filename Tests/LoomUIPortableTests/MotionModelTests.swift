import Foundation
@testable import LoomCore
import XCTest

final class MotionModelTests: XCTestCase {
    func testLongTracksFindTheLastKeyBeforeTheMoment() throws {
        let keys = (0 ..< 200).map { Double($0 / 2 * 2) / 200 }
        let segments = LoomKeyframeSegments(count: 200, in: LoomKeyframes(values: [:], times: keys, duration: 1))
        for step in -5 ... 205 {
            let progress = Double(step) / 200
            XCTAssertEqual(try XCTUnwrap(segments.sample(at: progress)).from, keys.lastIndex { $0 <= progress } ?? 0, "\(progress)")
        }
    }

    func testABarOrATrackWithABrokenLengthEnds() throws {
        XCTAssertNil(LoomKeyframeClock(LoomKeyframes(values: [:], duration: 1), start: .nan).progress(at: 5))
    }
}
