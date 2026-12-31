#if os(Linux)
import Foundation
@testable import LinuxPortal
import PlatformLinux
import PlatformServices
import XCTest

final class HostScreenShareTests: XCTestCase, PortalScreenCastBus {
    private var reply: (UInt32?) -> Void = { _ in }
    func availableSourceTypes(reply: @escaping (UInt32?) -> Void) { self.reply = reply }

    private let settings = PlatformSharePreviewSettings(maximumWidth: 270, maximumHeight: 180, framesPerSecond: 0.5, showsCursor: false)

    func testTheOneSourceOfTheEngineIsOfferedAsThePortalAnswers() throws {
        let sharing = try XCTUnwrap(HostScreenShare(environment: ["WAYLAND_DISPLAY": "wayland-0"], portal: self, makeSurface: { nil }))
        XCTAssertEqual(sharing.sources(), [])
        for (answer, title) in [(3, "Screen or window"), (nil, nil), (1 | 4, "Screen"), (4, nil), (2, "Screen or window"), (0, nil)] as [(UInt32?, String?)] {
            reply(answer)
            XCTAssertEqual(sharing.sources(), title.map { [PlatformShareSource(id: "desktop_capturer_pipewire", kind: .screen, title: $0, pixelWidth: 0, pixelHeight: 0)] } ?? [])
        }
        XCTAssertNil(sharing.preview(of: "desktop_capturer_pipewire", settings))
    }

    func testOnlySourcesThatX11CanNameHaveAPreview() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["DISPLAY"]?.isEmpty == false, environment["WAYLAND_DISPLAY"] == nil else { throw XCTSkip("needs an X11 display") }
        final class Surface: PlatformVideoSurface {
            func show(_ frame: PlatformVideoFrame) {}
            func clear() {}
            func setAspectFill(_ fill: Bool) {}
        }
        let content = NSObject()
        let sharing = try XCTUnwrap(HostScreenShare(environment: environment, portal: nil, makeSurface: { (content, Surface()) }))
        XCTAssertEqual(sharing.sources().first?.kind, .screen)
        for id in ["", "30", "desktop_capturer_pipewire", "desktop_capturer_screen_-1", "desktop_capturer_window_0", "desktop_capturer_window_-2",
                   "desktop_capturer_window_4294967296", "desktop_capturer_window_030"] {
            XCTAssertNil(sharing.preview(of: id, settings), id)
        }
        XCTAssertNotNil(sharing.preview(of: "desktop_capturer_window_4294967295", settings))
        XCTAssertTrue(sharing.preview(of: "desktop_capturer_screen_0", settings)?.content === content)
        var still = settings
        still.framesPerSecond = 0
        XCTAssertNil(sharing.preview(of: "desktop_capturer_screen_0", still))
    }
}
#endif
