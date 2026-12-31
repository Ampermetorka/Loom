import Foundation
import LoomGeometry
import XCTest

final class VariableBlurMaskTests: XCTestCase {
    func testMaskHeightStaysWithinItsLimits() {
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: -5), 1)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 33.5), 33.5)
        XCTAssertEqual(LoomVariableBlurMask.maskHeight(for: 5000), 2048)
        XCTAssertEqual(LoomVariableBlurMask.captureDensity, 1.5)
    }
}
