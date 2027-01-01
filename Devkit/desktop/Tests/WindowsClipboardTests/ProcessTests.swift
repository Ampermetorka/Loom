#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows
import WinSDK
import XCTest
@testable import WindowsClipboard

final class ProcessTests: XCTestCase {
    private let own = ProcessInfo.processInfo.processIdentifier

    private func open(style: Int32, extended: Int32 = 0) throws -> HWND {
        let name = Array("STATIC".utf16) + [0]
        let window = CreateWindowExW(DWORD(extended | WS_EX_NOACTIVATE), name, name, DWORD(bitPattern: style), -4000, -4000, 80, 80, nil, nil, nil, nil)
        let opened = try XCTUnwrap(window)
        addTeardownBlock { DestroyWindow(opened) }
        return opened
    }

    func testTheCurrentProcessIsRunning() throws {
        let workspace = WindowsPlatform(FakeOwner()).workspace
        let current = try XCTUnwrap(workspace.runningApplication(processIdentifier: own))
        XCTAssertTrue(current.isCurrent)
        XCTAssertFalse(current.isTerminated)
        XCTAssertFalse(try XCTUnwrap(current.localizedName).isEmpty)
        for missing in [Int32(-1), 0, .max] { XCTAssertNil(workspace.runningApplication(processIdentifier: missing)) }
    }

    func testAWindowOutsideEveryScreenHasNoInfo() throws {
        let window = try open(style: Int32(bitPattern: UInt32(WS_POPUP)) | WS_VISIBLE)
        let screens = try XCTUnwrap(HostDisplays.connect())
        for number in [Int(bitPattern: window), 0, -1, .max] { XCTAssertNil(screens.windowInfo(number: number)) }
    }

    func testTheApplicationNamesTheComputer() {
        XCTAssertEqual(WindowsPlatform(FakeOwner(), tray: { nil }).application.deviceModelName, HostText.read(loom_device_model))
    }

    func testAProtectedWindowIsLeftOutOfCaptures() throws {
        let protection = WindowsPlatform(FakeOwner()).captureProtection
        let window = try open(style: Int32(bitPattern: UInt32(WS_POPUP)))
        for (protected, expected) in [(true, 0x11), (false, 0)] as [(Bool, DWORD)] {
            var affinity = DWORD.max
            XCTAssertTrue(protection.setProtected(protected, for: .window(UInt(bitPattern: window))))
            XCTAssertTrue(GetWindowDisplayAffinity(window, &affinity))
            XCTAssertEqual(affinity, expected)
        }
        for foreign in [UInt(bitPattern: GetShellWindow()), .max] { XCTAssertFalse(protection.setProtected(true, for: .window(foreign))) }
    }

    func testAPackagedProgramIsKnownByItsAppID() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["LOOM_PROGRAMS_SMOKE"] == "1")
        let app = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
        let platform = WindowsPlatform(FakeOwner())
        XCTAssertTrue(HostShell().openURI("ms-settings:"))
        var window: HWND?, isFound = false
        for _ in 0..<200 where !isFound {
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
            window = FindWindowExW(nil, window, Array("ApplicationFrameWindow".utf16) + [0], nil)
            guard let content = FindWindowExW(window, nil, Array("Windows.UI.Core.CoreWindow".utf16) + [0], nil) else { continue }
            var owner: DWORD = 0
            GetWindowThreadProcessId(content, &owner)
            isFound = platform.workspace.runningApplication(processIdentifier: Int32(owner))?.bundleIdentifier == app
        }
        let settings = try XCTUnwrap(isFound ? window : nil)
        defer { PostMessageW(settings, UINT(WM_CLOSE), 0, 0) }
        let info = try XCTUnwrap(platform.screens.windowInfo(number: Int(bitPattern: settings)))
        XCTAssertFalse(try XCTUnwrap(info.title).isEmpty)
        XCTAssertEqual(info.ownerName, info.title)
        XCTAssertTrue(platform.screens.all.contains { $0.frame.intersects(info.frame) })
    }

    func testTheProgramInFrontIsRunning() throws {
        guard let front = WindowsPlatform(FakeOwner()).workspace.frontmostApplication else { throw XCTSkip("Nothing is in front") }
        XCTAssertFalse(front.isTerminated)
        XCTAssertFalse(try XCTUnwrap(front.localizedName).isEmpty)
    }

    func testTheProcessKnowsItsTimeAndMemory() throws {
        let usage = WindowsPlatform(FakeOwner()).processUsage
        XCTAssertGreaterThan(try XCTUnwrap(usage.cpuSeconds), 0)
        XCTAssertGreaterThan(try XCTUnwrap(usage.memoryBytes), 0)
    }
}
#endif
