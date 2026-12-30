import LoomCore
import XCTest

final class SliderLayoutTests: XCTestCase {
    func testSharedControlPalettesAndGeometry() {
        let show: (ColorRef?, String) -> ColorRef = { $0 ?? .token($1) }
        let time = LoomTimePickerPalette(resolve: show)
        XCTAssertEqual(time.selected, .token("accentText"))
        XCTAssertEqual(LoomSegmentsInks.disabledOpacity, 0.45)
    }
}
