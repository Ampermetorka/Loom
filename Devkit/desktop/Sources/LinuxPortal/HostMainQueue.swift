import CLoomHost
import Foundation
import PlatformLinux
import PlatformServices

enum HostMainQueue {
    static var wake: () -> Void = { loom_host_signal() }

    static func async(_ work: @escaping () -> Void) {
        DispatchQueue.main.async(execute: work)
        wake()
    }
}

extension PortalFilePanels {
    convenience init(bus: PortalBus) { self.init(bus: bus, deliver: HostMainQueue.async) }
}

extension PortalLocation {
    convenience init(bus: PortalLocationBus) { self.init(bus: bus, deliver: HostMainQueue.async) }
}

final class CapturePermissionsWithoutPortal: PlatformCapturePermissions {
    private let camera: PlatformCapturePermissions

    init(camera: PlatformCapturePermissions) { self.camera = camera }

    func status(of device: PlatformCaptureDevice) -> PlatformPermissionStatus { device == .audio ? .granted : camera.status(of: device) }

    func request(_ device: PlatformCaptureDevice, completion: @escaping (Bool) -> Void) {
        guard device == .audio else { return camera.request(device, completion: completion) }
        HostMainQueue.async { completion(true) }
    }
}

extension PortalCapturePermissions {
    convenience init(bus: PortalCameraBus) { self.init(bus: bus, deliver: HostMainQueue.async) }
}

extension PortalAppearance {
    convenience init(bus: PortalAppearanceBus) { self.init(bus: bus, deliver: HostMainQueue.async) }
}
