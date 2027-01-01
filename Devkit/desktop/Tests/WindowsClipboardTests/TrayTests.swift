#if LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import XCTest
#if os(Windows)
import WinSDK
#endif
@testable import WindowsClipboard

final class TrayTests: XCTestCase {
    func testTheApplicationMakesStatusItemsAndLeavesTheRestToTheBase() throws {
        let saved = Platform.current
        defer { Platform.install(saved) }
        let tray = HostStatusItem { $0() }, platform = WindowsPlatform(FakeOwner(), tray: { tray })
        XCTAssertTrue(platform.application.makeStatusItem() === tray)
        XCTAssertNil(WindowsPlatform(FakeOwner(), tray: { nil }).application.makeStatusItem())
        XCTAssertEqual(platform.application.isRunning, saved.application.isRunning)
        XCTAssertEqual(platform.application.deviceModelName, saved.application.deviceModelName)
        XCTAssertEqual(platform.application.isRightToLeft, saved.application.isRightToLeft)
    }

    func testWithoutATrayTheBaseApplicationStaysInstalled() {
        let saved = Platform.current
        XCTAssertTrue(WindowsPlatform(FakeOwner()).application === saved.application)
    }

    #if os(Windows)
    func testSystemTray() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_TRAY_SMOKE"] == "1")
        let picture = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
            .appendingPathComponent("media/fixtures/sample.png").path
        let tray = try XCTUnwrap(HostStatusItem.connect(deliver: WindowsPlatform.onMain)?() as? HostStatusItem)
        var events: [String] = [], updates = 0
        func hear(_ event: String) {
            XCTAssertTrue(Thread.isMainThread)
            events.append(event)
        }
        @discardableResult func post(_ message: UINT, _ wParam: WPARAM, _ lParam: LPARAM, waiting: TimeInterval = 0.5) -> Bool {
            let window = "LoomTrayHost".withCString(encodedAs: UTF16.self) { FindWindowW($0, nil) }
            XCTAssertNotNil(window)
            let posted = PostMessageW(window, message, wParam, lParam)
            RunLoop.main.run(until: Date(timeIntervalSinceNow: waiting))
            return posted
        }
        tray.onActivate = { hear("activate") }
        tray.onSecondaryActivate = { hear("secondary") }
        tray.onMenuAction = hear
        tray.setTooltip("Loom tray smoke test")
        tray.setMenu([PlatformStatusMenuItem(id: "open", title: "Open"), .separator(id: "line"), PlatformStatusMenuItem(id: "quit", title: "Quit", isEnabled: false)])
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        let icon = LPARAM(1 << 16), callback = UINT(WM_APP)
        post(callback, 0, icon | 0x400)
        post(callback, 0, icon | LPARAM(WM_MBUTTONUP))
        post(callback, WPARAM(300 << 16 | 300), icon | LPARAM(WM_CONTEXTMENU))
        post(UINT(WM_KEYDOWN), WPARAM(VK_DOWN), 0)
        post(UINT(WM_KEYDOWN), WPARAM(VK_RETURN), 0)
        XCTAssertEqual(events, ["activate", "secondary", "open"])
        tray.onSecondaryActivate = {
            updates += 1
            tray.setTooltip("\(updates)")
        }
        for index in 0 ..< 50 {
            XCTAssertTrue(post(callback, 0, icon | LPARAM(WM_MBUTTONUP), waiting: 0))
            tray.setTooltip("press \(index)")
        }
        RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.5))
        XCTAssertEqual(updates, 50)
        tray.setIcon(PlatformStatusIcon(name: picture))
        Thread.sleep(forTimeInterval: 1.5)
        tray.setTooltip(String(repeating: "я", count: 300))
        Thread.sleep(forTimeInterval: 1.5)
        tray.remove()
    }
    #endif
}
#endif
