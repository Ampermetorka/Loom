import XCTest
@testable import LoomCore

final class MovingMaskTests: XCTestCase {
    func testPendingAndThinkingReadTheirOptions() throws {
        let pending = try XCTUnwrap(LoomMovingMask("pending", width: 200, at: 0))
        let thinking = try XCTUnwrap(LoomMovingMask("thinking", width: 200, at: 0))
        XCTAssertEqual([pending.reach * 2, pending.middle], [80, 0.3])
        XCTAssertEqual([thinking.reach * 2, thinking.middle], [200, 0.6])
        XCTAssertEqual(LoomMovingMask("thinking", width: 20, at: 0)?.reach, 40)
        let custom = recordValue(["value": "pending", "period": .int(2), "alpha": .double(1.5), "band": .int(-4)])
        let start = try XCTUnwrap(LoomMovingMask(custom, width: 50, at: 0))
        XCTAssertEqual([start.reach * 2, start.middle], [80, 1])
        XCTAssertEqual(start.center, LoomMovingMask(custom, width: 50, at: 2)?.center)
        XCTAssertNotEqual(start.center, LoomMovingMask(custom, width: 50, at: 1)?.center)
        for other in ["circle", .null, recordValue(["image": "star"])] as [Value] {
            XCTAssertNil(LoomMovingMask(other, width: 50, at: 0))
        }
    }

    func testAShimmerIsAsWideAsTheGradientOnTheMac() throws {
        for (time, stops) in [(0, SpoilerDustPlan.shimmerFromLocations), (Double(1.6).nextDown, SpoilerDustPlan.shimmerToLocations)] {
            let mask = try XCTUnwrap(LoomMovingMask("shimmer", width: 200, at: time))
            for (edge, stop) in zip([mask.center - mask.reach, mask.center, mask.center + mask.reach], stops) { XCTAssertEqual(Double(edge), 200 * stop, accuracy: 1e-6) }
        }
    }
}
