import CLoomHost
import Foundation
import HostInput
import PlatformServices

final class HostMemoryPressure: PlatformMemoryPressure {
    static let levels = HostEventObservers<PlatformMemoryPressureLevel?>(stop: { loom_memory_stop() })

    func observe(on queue: DispatchQueue, _ handler: @escaping (PlatformMemoryPressureLevel) -> Void) -> PlatformObservation {
        let shortages = PlatformMemoryShortages(queue: queue, handler: handler)
        shortages.follow(Self.levels.add { [weak shortages] level in
            shortages?.report(level)
            if level != nil { HostMainQueue.wake() }
        })
        loom_memory_observe { HostMemoryPressure.levels.notify([nil, .warning, .critical][Int($0)]) }
        return shortages
    }
}
