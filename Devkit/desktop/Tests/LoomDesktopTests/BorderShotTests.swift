@testable import LoomDesktop
@testable import LoomRenderer
import LoomCompiler
import LoomCore
import XCTest

final class BorderShotTests: XCTestCase {
    func testCornerValuesAndInsetLimits() throws {
        XCTAssertNil(LoomCornerGeometry(.null, fallback: 7))
        let corners = try XCTUnwrap(LoomCornerGeometry(["all": 20, "topLeading": 80, "bottomTrailing": -5], fallback: 7))
        let size = CGSize(width: 80, height: 50)
        XCTAssertEqual(corners.fitted(to: size, inset: 5),
                       LoomCornerGeometry(topLeading: 25, topTrailing: 15, bottomLeading: 15, bottomTrailing: 0))
        let mask = corners.fitted(to: size, inset: 5, proportional: true)
        XCTAssertEqual(mask.topLeading + mask.bottomLeading, 50, accuracy: 0.00001)
        XCTAssertEqual(mask.topLeading, 5 * mask.topTrailing, accuracy: 0.00001)
        XCTAssertEqual(mask.bottomTrailing, 0)
        let fallback = try XCTUnwrap(LoomCornerGeometry(["topTrailing": 2], fallback: 7))
        XCTAssertEqual(fallback.topLeading, 7)
        XCTAssertEqual(fallback.topTrailing, 2)
    }
}
