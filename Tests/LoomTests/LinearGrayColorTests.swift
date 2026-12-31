import LoomCore
import XCTest

final class LinearGrayColorTests: XCTestCase {
    func testAColorGetsTheGrayOfItsPixel() {
        for color: UInt32 in [0xff0000ff, 0x00ff00ff, 0x0000ffff, 0x3388ffff, 0x102030ff] {
            var pixel = [UInt8(color >> 8 & 0xff), UInt8(color >> 16 & 0xff), UInt8(color >> 24), 255]
            XCTAssertTrue(LoomLinearGray.convert(&pixel, width: 1, height: 1, row: 4))
            let shade = UInt32(pixel[0])
            XCTAssertEqual(LoomLinearGray.rgba(color), shade << 24 | shade << 16 | shade << 8 | 0xff)
        }
    }

    func testAlphaAndNeutralColorsStay() {
        XCTAssertEqual(LoomLinearGray.rgba(0x070707_40), 0x070707_40)
        XCTAssertEqual(LoomLinearGray.rgba(0xff0000_00) & 0xff, 0)
        XCTAssertEqual(LoomLinearGray.rgba(0xff0000_40), LoomLinearGray.rgba(0xff0000_ff) & 0xffffff00 | 0x40)
    }
}
