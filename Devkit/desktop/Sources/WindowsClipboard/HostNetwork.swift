#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostNetwork: PortableNetwork {
    private static let observers = HostObservers()
    private let address: () -> Data?

    init(address: @escaping () -> Data?) { self.address = address }

    override func observePath(on queue: DispatchQueue, _ handler: @escaping (PlatformNetworkPath) -> Void) -> PlatformObservation {
        let watch = PlatformWatch(queue: queue, handler: handler)
        let refresh: () -> Void = { [weak watch, address] in
            watch?.refresh { reply in
                let network = loom_network_state()
                reply(PlatformNetworkPath(isConnected: network.connected, isMetered: network.metered, address: address()))
            }
            loom_host_signal()
        }
        watch.follow(Self.observers.add(refresh))
        loom_network_observe { HostNetwork.changed() }
        queue.async(execute: refresh)
        loom_host_signal()
        return watch
    }

    static func changed() { observers.notify() }
}
#endif
