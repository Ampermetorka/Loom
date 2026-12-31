import CLoomHost
import PlatformLinux
import PlatformServices

final class HostDisplayAwake: PortalInhibitBus {
    func inhibitIdle(token: String, reason: String, reply: @escaping (String?) -> Void) {
        loom_portal_inhibit(token, reason)
        reply(token)
    }

    func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation { PlatformBlockObservation {} }
    func close(handle: String) { loom_portal_close(handle) }
}
