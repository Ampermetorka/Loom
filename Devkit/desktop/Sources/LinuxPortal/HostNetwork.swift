import CLoomHost
import Foundation
import PlatformServices

final class HostNetwork: PortableNetwork {
    private let bus: HostPortalBus
    private let address: () -> Data?

    init(bus: HostPortalBus, address: @escaping () -> Data?) {
        (self.bus, self.address) = (bus, address)
        super.init()
    }

    override func observePath(on queue: DispatchQueue, _ handler: @escaping (PlatformNetworkPath) -> Void) -> PlatformObservation {
        let watch = PlatformWatch(queue: queue, handler: handler)
        watch.follow(bus.watchNetwork { [weak watch, address] network in
            watch?.refresh { reply in
                reply(network.map { PlatformNetworkPath(isConnected: $0.connected, isMetered: $0.metered, address: address()) } ?? .unknown)
            }
        })
        return watch
    }
}
