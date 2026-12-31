@testable import LoomCore
import XCTest

final class StripStretchTests: XCTestCase {
    func testAnEventIsReadForItsDeltaAndPhases() {
        let track = LoomScrollStretch.Track(furthest: 400, length: 300, start: true, end: true)
        var stretch = LoomScrollStretch()
        func send(_ dx: CGFloat, _ phase: LoomEventPhase = [], momentum: LoomEventPhase = [], from x: CGFloat, at time: Double) -> CGFloat {
            stretch.offset(after: InputEventStub(dx: dx, phase: phase, momentum: momentum, at: time), from: x, along: track, scale: 2, at: time)
        }
        XCTAssertEqual(send(-30, .began, from: 0, at: 10), 30)
        XCTAssertEqual(send(-20, momentum: .began, from: 370, at: 10.02), 390)
        XCTAssertFalse(stretch.isSettling)
        XCTAssertEqual(send(-20, momentum: .changed, from: 390, at: 10.04), 390)
        XCTAssertTrue(stretch.isSettling)
    }
}
