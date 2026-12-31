#if os(Linux)
import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostScreenShare: PlatformListedScreenSharing {
    private static let portalSource = "desktop_capturer_pipewire"

    private let isPortal: Bool
    private let makeSurface: () -> PlatformShareSurface?
    private let lock = NSLock()
    private var types: UInt32 = 0

    public init?(environment: [String: String], portal: PortalScreenCastBus?, makeSurface: @escaping () -> PlatformShareSurface?) {
        self.makeSurface = makeSurface
        isPortal = Self.isWaylandSession(environment)
        if isPortal {
            guard let portal else { return nil }
            portal.availableSourceTypes { [weak self] types in self?.lock.withLock { self?.types = types ?? 0 } }
        } else {
            var unread: [UInt8] = [0]
            guard environment["DISPLAY"]?.isEmpty == false, loom_screen_share_copy(&unread, 0) >= 0 else { return nil }
        }
    }

    private static func isWaylandSession(_ environment: [String: String]) -> Bool {
        guard environment["WAYLAND_DISPLAY"]?.isEmpty == false else { return false }
        return environment["XDG_SESSION_TYPE"]?.hasPrefix("wayland") ?? (environment["DISPLAY"]?.isEmpty != false)
    }

    public func currentSources() -> (screens: [PlatformShareSource], windows: [PlatformShareSource]) {
        guard isPortal else { return Self.listed() }
        let types = lock.withLock { self.types }
        guard types & 3 != 0 else { return ([], []) }
        return ([PlatformShareSource(id: Self.portalSource, kind: .screen, title: types & 2 != 0 ? "Screen or window" : "Screen", pixelWidth: 0, pixelHeight: 0)], [])
    }

    private static func listed() -> (screens: [PlatformShareSource], windows: [PlatformShareSource]) {
        var records = [UInt8](repeating: 0, count: 1 << 14)
        while true {
            let length = loom_screen_share_copy(&records, records.count)
            guard length > records.count else {
                records.removeSubrange(max(0, length)...)
                break
            }
            records = [UInt8](repeating: 0, count: length)
        }
        var screens: [(number: Int, width: Int, height: Int)] = [], windows: [PlatformShareSource] = []
        var rest = records[...]
        while rest.count > 12, let end = rest.dropFirst(12).firstIndex(of: 0) {
            let numbers = stride(from: rest.startIndex, to: rest.startIndex + 12, by: 4).map { start in
                rest[start ..< start + 4].reversed().reduce(0) { $0 << 8 | Int($1) }
            }
            let title = String(decoding: rest[rest.startIndex + 12 ..< end], as: UTF8.self)
            if title.isEmpty {
                screens.append((numbers[0], numbers[1], numbers[2]))
            } else if let window = PlatformShareSource.window(numbers[0], title: title, width: numbers[1], height: numbers[2]) {
                windows.append(window)
            }
            rest = rest[(end + 1)...]
        }
        return (PlatformShareSource.screens(screens), windows)
    }

    public func repeatReading(_ read: @escaping () -> Void) -> PlatformObservation { Self.scheduleSourceUpdates(read) }

    public func preview(of id: String, _ settings: PlatformSharePreviewSettings) -> PlatformSharePreview? {
        guard !isPortal, let target = PlatformShareSource.target(of: id), let number = UInt32(exactly: target.number),
              settings.framesPerSecond.isFinite, settings.framesPerSecond > 0, 1 / settings.framesPerSecond < 1e9, let surface = makeSurface() else { return nil }
        let share = LoomScreenShare(window: target.kind == .window ? UInt64(number) : 0, device: target.kind == .screen ? number : .max,
                                    width: UInt32(clamping: settings.maximumWidth), height: UInt32(clamping: settings.maximumHeight),
                                    frames_per_second: settings.framesPerSecond, cursor: settings.showsCursor)
        return PortableCameraPreview(surface) { receive in
            CameraFrames.observe(receive) { _ = loom_screen_share_start($0, share, CameraFrames.frame, CameraFrames.finish) }
        }
    }
}
#endif
