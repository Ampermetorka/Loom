#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import class LoomCore.LoomAlignedClock
import PlatformServices
import PlatformWindows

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

final class HostSessionEvents: WindowsSessionBus {
    func observe(_ handler: @escaping (WindowsSessionSignal, @escaping () -> Void) -> Void) -> PlatformObservation {
        HostSessionBus.shared.observe { change, handled in
            if change == .sleeping(false) { WindowsPlatform.onMain { NotificationCenter.default.post(name: LoomAlignedClock.clockDidChange, object: nil) } }
            handler(Self.signal(change), handled)
        }
    }

    private static func signal(_ change: DesktopSessionChange) -> WindowsSessionSignal {
        switch change {
        case let .sleeping(asleep): return asleep ? .suspend : .resume
        case let .displaysAsleep(asleep): return .displayPower(on: !asleep)
        case let .locked(locked): return .sessionLocked(locked)
        case let .active(active): return .sessionConnected(active)
        default: return .notificationLost
        }
    }
}
#endif
