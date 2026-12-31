import LoomCore
import XCTest

final class SliderLayoutTests: XCTestCase {
    func testSharedControlPalettesAndGeometry() {
        XCTAssertEqual(LoomSegmentsInks.disabledOpacity, 0.45)
    }
}
