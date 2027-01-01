import Foundation
import LoomGeometry
import XCTest

final class VariableBlurMaskTests: XCTestCase {
    func testMaskHeightStaysWithinItsLimits() {
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: -5), 1)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 33.5), 33.5)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 5000), 2048)
        XCTAssertEqual(LoomVariableBlurMask.captureDensity, 1.5)
        let stops = LoomVariableBlurMask.gradientStops
        XCTAssertEqual(stops.count, 90)
        XCTAssertEqual([stops[0].location, stops[0].alpha, stops[89].location, stops[89].alpha], [0, 1, 1, 0])
        XCTAssertTrue(zip(stops, stops.dropFirst()).allSatisfy { $0.location < $1.location && $0.alpha >= $1.alpha })
        XCTAssertEqual(stops[38].alpha, 0.6862745098039216 / 0.8470588235294118, accuracy: 1e-12)
    }
}
