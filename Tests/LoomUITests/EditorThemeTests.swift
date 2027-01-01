import AppKit
import XCTest
import LoomUI
@testable import LoomCore
@testable import LoomTools

final class EditorThemeTests: XCTestCase {
    func testChromeThemeParity() {
        let light = EditorDesign.chromeTheme(dark: false)
        let dark = EditorDesign.chromeTheme(dark: true)
        XCTAssertFalse(light.isDark)
        XCTAssertTrue(dark.isDark)
        XCTAssertEqual(Set(light.colors.keys), Set(dark.colors.keys))
        let named = ["editorBg", "gutter", "groupedBackground", "currentLine", "bracketFill", "bracketBorder", "red", "orange"]
        XCTAssertEqual(named.map { EditorDesignPalette.chromeColors(dark: true)[$0]?.hex }, [0x18222D, 0x141D27, 0x101820, 0x2EA6FF, 0x2EA6FF, 0x52B8FF, 0xEF5B5B, 0xFFB020])
    }
}
