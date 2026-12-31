#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostDisplays: PlatformScreens, PlatformWindowInspecting {
    private static let changes: HostObservers = HostObservers(start: { loom_displays_observe { HostDisplays.changes.notify() } })
    private static let listing = NSLock(), inspecting = NSLock()
    private static var listed: [LoomScreen] = []
    private static var inspected: PlatformWindowInfo?

    var main: PlatformScreen? { Self.screens().first(where: \.active).map(PlatformScreen.init) }
    var all: [PlatformScreen] { Self.screens().map(PlatformScreen.init) }
    func observeParameters(_ handler: @escaping () -> Void) -> PlatformObservation { Self.changes.add(handler) }

    func inspectWindow(number: Int) -> PlatformWindowInfo? {
        Self.inspecting.withLock {
            Self.inspected = nil
            loom_process_screen_window(UInt64(clamping: number)) { window, name, title in
                HostDisplays.inspected = PlatformWindowInfo(processIdentifier: window.process, layer: Int(window.layer),
                                                            ownerName: name.map { String(cString: $0) }, title: title.map { String(cString: $0) },
                                                            frame: CGRect(x: window.x, y: window.y, width: window.width, height: window.height))
            }
            return Self.inspected
        }
    }

    private static func screens() -> [LoomScreen] {
        listing.withLock {
            listed = []
            loom_displays_screens { HostDisplays.listed.append($0) }
            return listed
        }
    }
}

private extension PlatformScreen {
    init(_ screen: LoomScreen) {
        self.init(displayID: screen.id, frame: CGRect(x: screen.x, y: screen.y, width: screen.width, height: screen.height),
                  visibleFrame: CGRect(x: screen.work_x, y: screen.work_y, width: screen.work_width, height: screen.work_height),
                  backingScaleFactor: screen.scale, maximumFramesPerSecond: Int(screen.rate))
    }
}
#endif
