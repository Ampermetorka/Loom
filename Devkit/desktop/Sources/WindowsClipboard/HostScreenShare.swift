#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

final class HostScreenShare: WindowsShareHost {
    private static let lock = NSLock()
    private static var monitors: [WindowsMonitor?] = []
    private let shell = HostProcessShell()

    var currentProcessIdentifier: Int32 { ProcessInfo.processInfo.processIdentifier }

    func monitorsOfDisplayDevices() -> [WindowsMonitor?] {
        Self.lock.withLock {
            Self.monitors = []
            loom_displays_list { path, display in
                let bounds = WindowsRect(left: Int(display.left), top: Int(display.top), right: Int(display.right), bottom: Int(display.bottom))
                let work = WindowsRect(left: Int(display.work_left), top: Int(display.work_top), right: Int(display.work_right), bottom: Int(display.work_bottom))
                HostScreenShare.monitors.append(path.map { WindowsMonitor(devicePath: String(cString: $0), bounds: bounds, workArea: work, dpi: Int(display.dpi),
                                                                          refreshRate: Double(display.refresh), isPrimary: display.primary) })
            }
            return Self.monitors
        }
    }

    func windowsFromFrontToBack() -> [WindowsShareWindow] { shell.visibleWindows() }
    func answers(_ window: UInt, withinMilliseconds limit: UInt32) -> Bool { loom_screen_share_answers(UInt64(window), limit) }
    func title(of window: UInt) -> String { shell.title(of: window) ?? "" }

    func capture(_ target: WindowsShareTarget, _ settings: PlatformSharePreviewSettings,
                 receive: @escaping (PlatformCameraEvent) -> Void) -> PlatformObservation? {
        var share = LoomScreenShare(window: 0, device: .max,
                                    width: UInt32(clamping: settings.maximumWidth), height: UInt32(clamping: settings.maximumHeight),
                                    frames_per_second: settings.framesPerSecond, cursor: settings.showsCursor)
        switch target {
        case let .screen(device): share.device = UInt32(exactly: device) ?? .max
        case let .window(handle): share.window = UInt64(handle)
        }
        var started = true
        let observation = CameraFrames.observe(receive) { started = loom_screen_share_start($0, share, CameraFrames.frame, CameraFrames.finish) }
        guard started else {
            observation.cancel()
            return nil
        }
        return observation
    }
}
#endif
