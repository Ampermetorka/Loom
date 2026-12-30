import XCTest
@testable import LoomUI

final class GlassSpecParkingPolicyTests: XCTestCase {
    func testGlassPoolStopsAtSixteen() {
        typealias Policy = LoomHostedGlassParkingPolicy
        XCTAssertFalse(Policy.shouldRecycle(poolCount: 16))
    }
}
