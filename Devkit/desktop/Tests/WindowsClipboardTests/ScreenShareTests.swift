#if os(Windows) && LOOM_PLATFORM_SERVICES
import Foundation
import HostInput
import PlatformServices
import PlatformWindows
import WinSDK
import XCTest
@testable import WindowsClipboard

final class ScreenShareTests: XCTestCase {
    private let host = HostScreenShare()
    private let settings = PlatformSharePreviewSettings(maximumWidth: 100, maximumHeight: 100, framesPerSecond: 20, showsCursor: false)

    private func open(owner: OwnWindow? = nil, extended: Int32 = 0) throws -> OwnWindow {
        let window = try XCTUnwrap(OwnWindow(owner: owner?.handle, extended: extended))
        addTeardownBlock { window.close() }
        return window
    }

    private func openVisible(owner: OwnWindow? = nil, extended: Int32 = 0) throws -> OwnWindow {
        let window = try open(owner: owner, extended: extended)
        try XCTSkipUnless(IsWindowVisible(window.handle), "needs a visible desktop")
        return window
    }

    private func listed(_ window: OwnWindow) -> WindowsShareWindow? {
        host.windowsFromFrontToBack().first { $0.window.handle == window.number }
    }

    func testAShareIsPreviewedInWhatTheProgramMakes() {
        let former = WindowsPlatform.makeSharePreview, content = NSObject()
        defer { WindowsPlatform.makeSharePreview = former }
        WindowsPlatform.makeSharePreview = { (content, CameraRecording.makeLayer()) }
        XCTAssertTrue(WindowsPlatform(FakeOwner()).screenSharing?.preview(of: "desktop_capturer_window_1", settings)?.content === content)
    }

    func testAWindowHasATitleAndAnswersUntilItCloses() throws {
        let window = try open()
        XCTAssertEqual(host.title(of: window.number), "Loom preview")
        XCTAssertTrue(host.answers(window.number, withinMilliseconds: 1000))
        window.close()
        XCTAssertEqual(host.title(of: window.number), "")
        XCTAssertFalse(host.answers(window.number, withinMilliseconds: 10))
        XCTAssertNil(listed(window))
    }

    func testAVisibleWindowIsListedAsItIs() throws {
        let plain = try openVisible()
        let window = try XCTUnwrap(listed(plain))
        XCTAssertEqual(window.className.uppercased(), "STATIC")
        XCTAssertEqual(window.window.processIdentifier, host.currentProcessIdentifier)
        XCTAssertFalse(window.hasOwner || window.isAppWindow)
        XCTAssertTrue(try XCTUnwrap(listed(openVisible(owner: plain))).hasOwner)
        XCTAssertTrue(try XCTUnwrap(listed(openVisible(extended: WS_EX_APPWINDOW))).isAppWindow)
        ShowWindow(plain.handle, SW_HIDE)
        XCTAssertNil(listed(plain))
    }

    func testAPreviewEndsWhenItsWindowCloses() throws {
        let window = try open()
        let closed = expectation(description: "The preview has ended")
        let observation = host.capture(.window(window.number), settings) { event in
            guard case let .failed(failure) = event else { return }
            XCTAssertEqual(failure, .deviceRemoved)
            closed.fulfill()
        }
        XCTAssertNotNil(observation)
        window.close()
        wait(for: [closed], timeout: 10)
        observation?.cancel()
    }

    func testAPreviewShowsAVisibleWindow() throws {
        let window = try openVisible()
        let shown = expectation(description: "The window is shown")
        shown.assertForOverFulfill = false
        let closed = expectation(description: "The preview has ended")
        let observation = host.capture(.window(window.number), settings) { event in
            switch event {
            case let .frame(frame, _):
                XCTAssertEqual([frame.width, frame.height], [100, 50])
                if frame.planes.prefix(100 * 50).allSatisfy({ $0 == 235 }) { shown.fulfill() }
            case let .failed(failure):
                XCTAssertEqual(failure, .deviceRemoved)
                closed.fulfill()
            }
        }
        wait(for: [shown], timeout: 10)
        window.close()
        wait(for: [closed], timeout: 10)
        observation?.cancel()
    }
}

private final class OwnWindow {
    private(set) var handle: HWND?
    private let owner: HWND?
    private let closed = DispatchSemaphore(value: 0)
    private var isOpen = true

    init?(owner: HWND?, extended: Int32) {
        self.owner = owner
        let opened = DispatchSemaphore(value: 0)
        Thread.detachNewThread { [self] in
            let style = DWORD(WS_POPUP) | DWORD(WS_VISIBLE) | DWORD(SS_WHITERECT)
            handle = CreateWindowExW(DWORD(extended | WS_EX_NOACTIVATE), Array("STATIC".utf16) + [0], Array("Loom preview".utf16) + [0], style,
                                     -4000, -4000, 200, 100, self.owner, nil, nil, nil)
            opened.signal()
            var message = MSG()
            while IsWindow(handle), GetMessageW(&message, nil, 0, 0) {
                if message.message == UINT(WM_APP) { DestroyWindow(handle) }
                DispatchMessageW(&message)
            }
            closed.signal()
        }
        opened.wait()
        if handle == nil { return nil }
    }

    var number: UInt { UInt(bitPattern: handle) }

    func close() {
        guard isOpen else { return }
        isOpen = false
        if PostMessageW(handle, UINT(WM_APP), 0, 0) { closed.wait() }
    }
}
#endif
