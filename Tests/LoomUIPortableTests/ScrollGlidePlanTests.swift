import XCTest
@testable import LoomCore
@testable @_spi(LoomTools) import LoomUI

final class ScrollGlidePlanTests: XCTestCase {
    private func plan(velocity: CGFloat, maxY: CGFloat = 100_000, bounces: Bool = false) -> LoomGlidePlan {
        LoomGlidePlan(at: 10, from: 500, velocity: velocity, maxY: maxY, clipHeight: 600, bounceTop: bounces, bounceBottom: bounces, scale: 2)
    }

    func testSampledKeysReplayThePlan() {
        let plan = plan(velocity: 3000)
        let keys = plan.samples(from: 10)
        XCTAssertEqual(keys.times.first, 10)
        XCTAssertEqual(keys.times.last, plan.finish)
        XCTAssertEqual(keys.offsets.last, plan.rest)
        XCTAssertTrue(zip(keys.times, keys.times.dropFirst()).allSatisfy { $0 < $1 })
        let track = LoomGlideTrack(times: keys.times, offsets: keys.offsets, position: 0)
        for index in 1...20 {
            let time = plan.frames.frame(Double(index))
            XCTAssertEqual(track.offset(at: time), plan.offset(at: time), accuracy: 0.001)
        }
    }

    func testBrokenFramePeriodsBecomeASixtieth() {
        for period in [0, -1, Double.nan, .infinity] { XCTAssertEqual(LoomGlideFrames(phase: 3, period: period).period, 1.0 / 60) }
        XCTAssertEqual(LoomGlideFrames(phase: 3, period: 0.5).frame(4), 5)
        XCTAssertEqual(LoomGlideFrames(phase: 3, period: 0.5).nearestIndex(to: 5.2), 4)
    }

    func testAPageStepLeavesASliverOfTheOldPageAndFollowsTheAxis() {
        func element(_ kind: NodeKind) -> Element {
            let e = Element(node: 0, kind: kind)
            e.frame = CGRect(x: 0, y: 0, width: 300, height: 200)
            e.scrollOffset = CGPoint(x: 500, y: 400)
            return e
        }
        let page = element(.scroll)
        XCTAssertEqual(page.scrollOffset(turning: .down), 576)
        XCTAssertEqual(page.scrollOffset(turning: .up), 224)
        XCTAssertNil(page.scrollOffset(turning: .left))
        XCTAssertNil(page.scrollOffset(turning: .right))
        let strip = element(.hscroll)
        XCTAssertEqual(strip.scrollOffset(turning: .right), 776)
        XCTAssertEqual(strip.scrollOffset(turning: .left), 224)
        XCTAssertNil(strip.scrollOffset(turning: .up))
        XCTAssertNil(strip.scrollOffset(turning: .down))
        strip.frame.size.width = 10
        XCTAssertEqual(strip.scrollOffset(turning: .right), 501)
    }
}
