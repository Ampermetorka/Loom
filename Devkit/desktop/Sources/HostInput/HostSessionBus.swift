#if LOOM_PLATFORM_SERVICES && (os(Linux) || os(Windows))
import CLoomHost
import Foundation
import PlatformServices

public final class HostSessionBus {
    public static let shared = HostSessionBus()
    private let lock = NSLock()
    package private(set) var lastID: UInt64 = 0
    private let watchers = HostEventObservers<(id: UInt64, signal: DesktopSessionChange, handled: () -> Void)>()

    private init() {}

    public func observe(_ handler: @escaping (DesktopSessionChange, @escaping () -> Void) -> Void) -> PlatformObservation {
        let id = lock.withLock {
            lastID &+= 1
            return lastID
        }
        let listening = watchers.add { watcher in
            if watcher.id == id { handler(watcher.signal, watcher.handled) }
        }
        loom_session_observe(id) { signal, id, on, delay in HostSessionBus.shared.receive(signal, id: id, on: on == 1, delay: delay) }
        return PlatformBlockObservation {
            listening.cancel()
            loom_session_stop(id)
        }
    }

    package func receive(_ signal: UInt32, id: UInt64, on: Bool, delay: UInt64) {
        let signals: [DesktopSessionChange] = [.sleeping(on), .screenSaver(on), .active(on), .locked(on), .displaysAsleep(on), .loginServiceLost, .screenSaverServiceLost, .displayServiceLost, .notificationLost]
        guard signals.indices.contains(Int(signal)) else { return }
        #if os(Linux)
        watchers.notify((id, signals[Int(signal)], { loom_session_allow_sleep(delay) }))
        #else
        watchers.notify((id, signals[Int(signal)], {}))
        #endif
    }
}
#endif
