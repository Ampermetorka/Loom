#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import class LoomCore.LoomAlignedClock
import PlatformServices
import PlatformWindows
import WinSDK

final class HostShell: WindowsBrowserShell {
    private static let lock = NSLock()
    private static let recycling = HostReplies<[String]?>()
    private static var program: String?

    func openURI(_ uri: String) -> Bool { loom_workspace_visit(uri, "") }

    func openFile(_ path: String) -> Bool { loom_workspace_open(path) }

    func openBrowserItem(_ uri: String, progID: String) { _ = loom_workspace_visit(uri, progID) }

    func revealItems(_ paths: [String], inFolder folder: String) -> Bool { loom_workspace_reveal(folder, paths.joined(separator: "\n")) }

    func openFolder(_ folder: String) { _ = loom_workspace_reveal(folder, "") }

    func defaultProgID(forURLScheme scheme: String) -> String? {
        Self.lock.withLock {
            Self.program = nil
            loom_workspace_program(scheme) { HostShell.program = String(cString: $0) }
            return Self.program
        }
    }

    func recycle(_ paths: [String], completion: @escaping (Result<[String: String], Error>) -> Void) {
        let id = Self.recycling.add { moved in
            guard let moved else { return completion(.failure(WindowsWorkspaceError.recycleFailed)) }
            completion(.success(Dictionary(zip(paths, moved), uniquingKeysWith: { first, _ in first })))
        }
        loom_workspace_recycle(id, paths.joined(separator: "\n")) { id, kind, text in
            HostShell.recycling.answer(id, kind == 1 ? String(cString: text).split(separator: "\n").map(String.init) : nil)
        }
    }
}

final class HostSessionObservers {
    let queue = DispatchQueue(label: "loom-session")
    private let lock = NSLock()
    private let start: (UInt32) -> Void
    private let stop: () -> Void
    private var lastID: UInt32 = 0
    private var firstID: UInt32 = 0
    private var handlers: [UInt32: (WindowsSessionSignal, @escaping () -> Void) -> Void] = [:]
    private var watch: UInt32 = 0
    private var neededWatch: UInt32 { lock.withLock { handlers.isEmpty ? 0 : firstID } }

    init(start: @escaping (UInt32) -> Void, stop: @escaping () -> Void) {
        (self.start, self.stop) = (start, stop)
    }

    func add(_ handler: @escaping (WindowsSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
        let id = lock.withLock { () -> UInt32 in
            lastID += 1
            if handlers.isEmpty { firstID = lastID }
            handlers[lastID] = handler
            return lastID
        }
        updateWatch()
        return PlatformBlockObservation { [self] in
            let removed = lock.withLock { handlers.removeValue(forKey: id) }
            updateWatch()
            withExtendedLifetime(removed) {}
        }
    }

    func receive(_ signal: WindowsSessionSignal, from watch: UInt32) {
        queue.async { [self] in
            if watch == neededWatch { notify(signal) }
        }
    }

    func send(_ signal: WindowsSessionSignal) {
        queue.async { [self] in notify(signal) }
    }

    private func updateWatch() {
        queue.async { [self] in
            let needed = neededWatch
            guard needed != watch else { return }
            watch = needed
            if needed == 0 { stop() } else { start(needed) }
        }
    }

    private func notify(_ signal: WindowsSessionSignal) {
        for id in lock.withLock({ handlers.keys.sorted() }) { lock.withLock { handlers[id] }?(signal, {}) }
    }
}

final class HostSessionEvents: WindowsSessionBus {
    static let observers: HostSessionObservers = HostSessionObservers(
        start: { watch in
            loom_session_observe(watch) { watch, kind, value in
                guard let signal = HostSessionEvents.signal(kind, value) else { return }
                HostSessionEvents.observers.receive(signal, from: watch)
            }
        },
        stop: { loom_session_stop() }
    )

    func observe(_ handler: @escaping (WindowsSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
        loom_workspace_observe { HostSessionEvents.changed(sleeping: $0) }
        return Self.observers.add(handler)
    }

    static func changed(sleeping: Bool) {
        if !sleeping { NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil) }
        observers.send(sleeping ? .suspend : .resume)
    }

    static func signal(_ kind: UInt32, _ value: UInt32) -> WindowsSessionSignal? {
        switch kind {
        case 0: return WindowsSessionSignal.sessionChange(wParam: value)
        case 1: return WindowsSessionSignal.powerBroadcast(wParam: UInt32(PBT_POWERSETTINGCHANGE), displayPowerState: value)
        default: return .notificationLost
        }
    }
}
#endif
