@testable import LoomCore
import XCTest

final class SurfaceAndMaterialRulesTests: XCTestCase {
    func testBlendModesMatchDesktopAndUIRules() {
        XCTAssertEqual(LoomBlendMode.modeNames.count, 19)
        XCTAssertEqual(LoomBlendMode.desktopMode("multiply")?.index, 1)
        XCTAssertEqual(LoomBlendMode.desktopMode("multiply")?.linear, true)
        XCTAssertEqual(LoomBlendMode.desktopMode("multiplyBlendMode")?.index, 1)
        XCTAssertEqual(LoomBlendMode.desktopMode("multiplyBlendMode")?.linear, false)
        XCTAssertEqual(LoomBlendMode.desktopMode("plusL")?.index, 17)
        XCTAssertEqual(LoomBlendMode.desktopMode("plusL")?.linear, false)
        XCTAssertEqual(LoomBlendMode.desktopMode("plusD")?.index, 16)
        XCTAssertEqual(LoomBlendMode.desktopMode("plusD")?.linear, false)
        XCTAssertNil(LoomBlendMode.desktopMode("sourceIn"))
        XCTAssertNil(LoomBlendMode.desktopMode("unknown"))
        XCTAssertNil(LoomBlendMode.desktopLayerFilter("multiply"))
        XCTAssertNil(LoomBlendMode.desktopLayerFilter("plusFoo"))
        XCTAssertEqual(LoomBlendMode.desktopLayerFilter("plusL")?.index, 17)
        XCTAssertEqual(LoomBlendMode.desktopLayerFilter("softLightBlendMode")?.index, 8)
    }

    func testMaterialKindsAndBackdrops() {
        XCTAssertEqual(LoomMaterialKind.allCases.count, 9)
        XCTAssertTrue(LoomMaterialKind.light.isFull)
        XCTAssertTrue(LoomMaterialKind.dark.isFull)
        XCTAssertTrue(LoomMaterialKind.ultraDark.isFull)
        XCTAssertTrue(LoomMaterialKind.menu.isFull)
        XCTAssertTrue(LoomMaterialKind.selection.isFull)
        XCTAssertFalse(LoomMaterialKind.window.isFull)
        XCTAssertFalse(LoomMaterialKind.hudWindow.isFull)
        XCTAssertFalse(LoomMaterialKind.titlebar.isFull)
        XCTAssertFalse(LoomMaterialKind.popover.isFull)
        XCTAssertEqual(LoomMaterialRule.clampedBlur(nil, fallback: 20), 20)
        XCTAssertEqual(LoomMaterialRule.clampedBlur(-5, fallback: 20), 0)
        XCTAssertEqual(LoomMaterialRule.clampedBlur(999, fallback: 20), 200)
        XCTAssertEqual(LoomMaterialRule.blurSaturation(for: .window, isDark: false), 2.2)
        XCTAssertEqual(LoomMaterialRule.blurSaturation(for: .window, isDark: true), 2.4)
        XCTAssertEqual(LoomMaterialRule.blurSaturation(for: .dark, isDark: false), 2.4)
        let standard = LoomMaterialRule.backdrop(for: .popover, isDark: false)
        XCTAssertEqual(standard.blur, 30)
        XCTAssertEqual(standard.plainAlpha, Double(LoomMaterialRule.standardTintAlpha))
        XCTAssertNil(standard.solidRGB)
        let light = LoomMaterialRule.backdrop(for: .light, isDark: true)
        XCTAssertEqual(light.darkenRGB, 0xf0f0f0)
        XCTAssertEqual(light.toneAlpha, 0.3)
        let darkMenu = LoomMaterialRule.backdrop(for: .menu, isDark: true)
        XCTAssertEqual(darkMenu.solidRGB, 0x282828)
        let lightMenu = LoomMaterialRule.backdrop(for: .selection, isDark: false)
        XCTAssertEqual(lightMenu.solidRGB, 0xf6f6f6)
    }
}
