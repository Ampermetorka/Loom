#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import WinSDK
import XCTest
@testable import WindowsClipboard

final class ScreensTests: XCTestCase {
    func testScreensMatchTheSession() throws {
        let screens = try XCTUnwrap(HostDisplays.connect())
        for screen in screens.all { print("display smoke: \(screen.displayID ?? 0) \(screen.frame) \(screen.visibleFrame) \(screen.backingScaleFactor) \(screen.maximumFramesPerSecond) Hz") }
        let primary = try XCTUnwrap(screens.primary)
        XCTAssertEqual(screens.all.count, Int(GetSystemMetrics(SM_CMONITORS)))
        XCTAssertEqual(primary.frame.origin, .zero)
        XCTAssertEqual(primary.frame.width * primary.backingScaleFactor, CGFloat(GetSystemMetrics(SM_CXSCREEN)), accuracy: 1)
        XCTAssertEqual(primary.frame.height * primary.backingScaleFactor, CGFloat(GetSystemMetrics(SM_CYSCREEN)), accuracy: 1)
        XCTAssertTrue(screens.all.allSatisfy { $0.frame.contains($0.visibleFrame) && $0.maximumFramesPerSecond > 0 })
        XCTAssertEqual(Set(screens.all.map(\.displayID)).count, screens.all.count)
        XCTAssertTrue(screens.all.contains(try XCTUnwrap(screens.main)))
        XCTAssertEqual(screens.all, screens.all)
    }

    func testThePlatformInstallsTheScreens() {
        let previous = Platform.current
        defer { Platform.install(previous) }
        WindowsPlatform.install()
        XCTAssertTrue(Platform.current.screens is HostDisplays)
        XCTAssertFalse(Platform.current.screens.all.isEmpty)
    }
}
#endif
