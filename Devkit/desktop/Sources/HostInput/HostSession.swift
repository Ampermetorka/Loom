#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import class LoomCore.LoomAlignedClock
import PlatformServices

public final class HostSession: DesktopSessionSource {
    public static let shared: HostSession = {
        loom_session_observe { HostSession.shared.receive($0, lock: $1, delay: $2) }
        #if os(Linux)
        return HostSession(allowSleep: loom_session_allow_sleep)
        #else
        return HostSession()
        #endif
    }()

    private static let events: [PlatformWorkspaceEvent] = [
        .willSleep, .didWake, .screensDidSleep, .screensDidWake, .screenDidLock, .screenDidUnlock, .sessionDidBecomeActive, .sessionDidResignActive,
    ]
    private let observers = Dictionary(uniqueKeysWithValues: events.map { ($0, HostObservers()) })
    private let allowSleep: (UInt64) -> Void
    private let lock = NSLock()
    private var isLocked: Bool?

    package init(allowSleep: @escaping (UInt64) -> Void = { _ in }) { self.allowSleep = allowSleep }

    public var isScreenLocked: Bool? { lock.withLock { isLocked } }

    public func observe(_ event: PlatformWorkspaceEvent, _ handler: @escaping () -> Void) -> PlatformObservation {
        observers[event]?.add(handler) ?? PlatformBlockObservation {}
    }

    package func receive(_ events: UInt32, lock: Int32, delay: UInt64) {
        self.lock.withLock { isLocked = lock < 0 ? nil : lock == 1 }
        var told = Self.events.indices.filter { events >> $0 & 1 == 1 }.compactMap { observers[Self.events[$0]]?.pending(()) }
        if events >> Self.events.count == 1 {
            told.insert({ NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil) }, at: 0)
        }
        guard !told.isEmpty else { return allowSleep(delay) }
        HostMainQueue.async { [allowSleep] in
            told.forEach { $0() }
            allowSleep(delay)
        }
    }
}
#endif
