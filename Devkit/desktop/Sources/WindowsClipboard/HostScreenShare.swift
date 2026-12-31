#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

final class HostScreenShare: WindowsShareHost {
    private let shell = HostProcessShell()

    var currentProcessIdentifier: Int32 { ProcessInfo.processInfo.processIdentifier }

    func monitorsOfDisplayDevices() -> [WindowsMonitor?] { HostDisplays.monitorsOfDisplayDevices() }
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
