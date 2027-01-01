#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import PlatformServices

public final class HostDisplays: PlatformScreens {
    private static let changes = HostObservers()
    private static let lock = NSLock()
    private static var listed: [LoomScreen] = []

    private init() {}

    public static func connect() -> HostDisplays? {
        loom_displays_observe { HostDisplays.changes.notify() } ? HostDisplays() : nil
    }

    public var main: PlatformScreen? { Self.screens().first(where: \.active).map(PlatformScreen.init) }
    public var all: [PlatformScreen] { Self.screens().map(PlatformScreen.init) }
    public func observeParameters(_ handler: @escaping () -> Void) -> PlatformObservation { Self.changes.add(handler) }

    private static func screens() -> [LoomScreen] {
        lock.withLock {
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

#if os(Windows)
extension HostDisplays: PlatformWindowInspecting {
    private static let inspecting = NSLock()
    private static var inspected: PlatformWindowInfo?

    public func inspectWindow(number: Int) -> PlatformWindowInfo? {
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
}
#endif
#endif
