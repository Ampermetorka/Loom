#if LOOM_PLATFORM_SERVICES
import Foundation
import PlatformServices

public typealias HostObservers = HostEventObservers<Void>

public final class HostEventObservers<Event> {
    private let lock = NSLock()
    private let start: () -> Void
    private let stop: () -> Void
    private var lastID = 0
    private var handlers: [Int: (Event) -> Void] = [:]

    public init(start: @escaping () -> Void = {}, stop: @escaping () -> Void = {}) {
        (self.start, self.stop) = (start, stop)
    }

    public var count: Int { lock.withLock { handlers.count } }

    public func add(_ handler: @escaping (Event) -> Void) -> PlatformObservation {
        let id = lock.withLock { () -> Int in
            if handlers.isEmpty { start() }
            lastID += 1
            handlers[lastID] = handler
            return lastID
        }
        return PlatformBlockObservation { [self] in
            let removed = lock.withLock {
                let removed = handlers.removeValue(forKey: id)
                if handlers.isEmpty { stop() }
                return removed
            }
            withExtendedLifetime(removed) {}
        }
    }

    public func pending(_ event: Event) -> (() -> Void)? {
        let ids = lock.withLock { handlers.keys.sorted() }
        return ids.isEmpty ? nil : { [self] in for id in ids { lock.withLock { handlers[id] }?(event) } }
    }

    public func notify(_ event: Event) { pending(event)?() }
}

extension HostEventObservers where Event == Void {
    public func add(_ handler: @escaping () -> Void) -> PlatformObservation {
        add { _ in handler() }
    }

    public func notify() { notify(()) }
}
#endif
