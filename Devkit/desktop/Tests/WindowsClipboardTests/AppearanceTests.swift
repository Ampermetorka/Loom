#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import XCTest
@testable import WindowsClipboard

final class AppearanceTests: XCTestCase {
    func testThePlatformShowsTheAppearanceAndTheReaderOfTheSystem() {
        let appearance = HostAppearance(), accessibility = HostAccessibility(appearance: appearance, isReading: true)
        let platform = WindowsPlatform(FakeOwner(), appearance: appearance, accessibility: accessibility)
        XCTAssertTrue(platform.accessibility === accessibility)
        XCTAssertTrue(platform.accessibility.voiceOverEnabled)
        XCTAssertEqual(platform.application.effectiveAppearance, .light)
        XCTAssertNil(platform.application.accentColor)
        let changed = expectation(description: "changed")
        let observation = platform.application.observeAppearance { changed.fulfill() }
        defer { observation.cancel() }
        appearance.receive(LoomAppearance(red: 1, green: 0.5, blue: 0, alpha: 1, dark: true, reduced_motion: true, reduced_transparency: false), look: true, display: true)
        wait(for: [changed], timeout: 5)
        XCTAssertEqual(platform.application.effectiveAppearance, .dark)
        XCTAssertEqual(platform.application.accentColor?.green, 0.5)
        XCTAssertTrue(platform.accessibility.reduceMotion)
        XCTAssertFalse(platform.accessibility.reduceTransparency)
    }

    func testWithoutSettingsTheBaseStaysInstalled() {
        let platform = WindowsPlatform(FakeOwner())
        XCTAssertTrue(platform.application === Platform.current.application)
        XCTAssertTrue(platform.accessibility === Platform.current.accessibility)
    }

    #if os(Windows)
    func testWindowsReportsItsSettings() {
        XCTAssertEqual(HostAppearance.shared.platformAccentColor?.alpha, 1)
        XCTAssertEqual(HostAccessibility.shared.reduceMotion, HostAppearance.shared.reduceMotion)
    }
    #endif
}
#endif
