@testable import LoomCore
import XCTest
@testable import LoomUI

final class EntranceTracksTests: XCTestCase {
    func testABlurStopsAtTheLimitOfItsDocument() {
        XCTAssertEqual(LoomTrust.allCases.map(\.blurLimit), [30, 200, 200])
        XCTAssertEqual(LoomTrust.allCases.map { LoomLimits.of($0).blur }, [30, 200, 200])
    }

    func testAMotionBecomesOneCurveForEveryRenderer() {
        func progress(_ motion: LoomEntranceTrack.Motion, _ part: Double) -> Double {
            let curve = motion.curve(side: .named("linear"))
            return curve.progress(at: curve.duration * part)
        }
        XCTAssertEqual(LoomEntranceTrack.Motion.spring(.stiff, seconds: 0.3).curve(side: .named("linear")).duration, 0.3)
        XCTAssertEqual(progress(.spring(.stiff, seconds: 0.3), 0.5), 1.027215, accuracy: 1e-6)
        XCTAssertEqual(progress(.spring(.soft, seconds: 0.3), 0.5), 0.942038, accuracy: 1e-6)
        XCTAssertEqual(progress(.timed(2, .side), 0.25), 0.25)
        XCTAssertEqual(progress(.timed(2, .out), 0.5), 0.684643, accuracy: 1e-6)
        let own = LoomCurve(kind: .timing("easeIn"), duration: 0.7, delay: 0.1)
        XCTAssertEqual(LoomEntranceTrack.Motion.curve(own).curve(side: .named("linear")), own)
    }
}
