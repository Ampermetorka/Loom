#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostMemory: PlatformMemoryPressure {
    static let levels: HostEventObservers<PlatformMemoryPressureLevel?> = HostEventObservers(start: {
        loom_memory_observe { level in
            HostMemory.levels.notify(level == 0 ? nil : level == 1 ? .warning : .critical)
            loom_host_signal()
        }
    }, stop: { loom_memory_stop() })

    func observe(on queue: DispatchQueue, _ handler: @escaping (PlatformMemoryPressureLevel) -> Void) -> PlatformObservation {
        let shortages = PlatformMemoryShortages(queue: queue, handler: handler)
        shortages.follow(Self.levels.add { [weak shortages] in shortages?.report($0) })
        return shortages
    }
}
#endif
