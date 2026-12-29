import AppKit
import XCTest
@testable import LoomUI

final class ColorHexTests: XCTestCase {
    func testHexRejectsNonRGBDestinations() {
        let gray = NSColor(deviceWhite: 0.5, alpha: 1)
        XCTAssertNil(gray.loomHex(in: .deviceGray))
        XCTAssertNil(gray.loomHex(in: .deviceCMYK))
        XCTAssertNotNil(gray.loomHex(in: .sRGB))
    }

    func testSRGBHexFormattingClampingAndFallbacks() {
        let color = NSColor(srgbRed: 1, green: 0, blue: 0.5, alpha: 0.8)
        XCTAssertEqual(color.loomSRGBHex, "#FF0080CC")
        XCTAssertEqual(color.loomSRGBHex(uppercase: false), "#ff0080cc")

        let extended = NSColor(srgbRed: -0.2, green: 1.5, blue: 0, alpha: 1.2)
        XCTAssertEqual(extended.loomSRGBHex, "#00FF00FF")
        XCTAssertEqual(extended.loomSRGBHex(uppercase: false), "#00ff00ff")

        XCTAssertEqual(NSColor.white.loomSRGBHex, "#FFFFFFFF")
        XCTAssertEqual(NSColor.black.loomSRGBHex, "#000000FF")
        XCTAssertEqual(NSColor.clear.loomSRGBHex, "#00000000")
        XCTAssertEqual(NSColor.white.loomSRGBHex(uppercase: false), "#ffffffff")
        XCTAssertEqual(NSColor.black.loomSRGBHex(uppercase: false), "#000000ff")
        XCTAssertEqual(NSColor.clear.loomSRGBHex(uppercase: false), "#00000000")

        let pattern = NSColor(patternImage: NSImage(size: NSSize(width: 2, height: 2)))
        XCTAssertEqual(pattern.loomSRGBHex, "#00000000")
        XCTAssertEqual(pattern.loomSRGBHex(uppercase: false, fallback: "#000000ff"), "#000000ff")
        XCTAssertEqual(pattern.loomSRGBHex(uppercase: false, fallback: "clear"), "clear")
        XCTAssertNil(pattern.loomHex(in: .sRGB))
        XCTAssertNil(pattern.loomHex(in: .deviceRGB))

        let device = NSColor(deviceRed: 0.2, green: 0.4, blue: 0.6, alpha: 0.5)
        XCTAssertEqual(device.loomHex(in: .deviceRGB), "#33669980")
        XCTAssertEqual(device.loomDeviceRGBHex(uppercase: false), "#33669980")
        XCTAssertEqual(pattern.loomDeviceRGBHex(uppercase: false, fallback: "text"), "text")
    }
}
