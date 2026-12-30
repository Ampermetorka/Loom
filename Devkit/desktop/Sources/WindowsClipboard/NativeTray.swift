#if os(Windows) && LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import PlatformServices

final class NativeTray: TrayOwner {
    static let shared = NativeTray()

    private let lock = NSLock()
    private var connected = false
    private var lastHandler = 0
    private var handlers: [Int: (TrayNotice) -> Void] = [:]

    private init() {}

    func observe(_ handler: @escaping (TrayNotice) -> Void) -> PlatformObservation? {
        let id: Int? = lock.withLock {
            if !connected {
                connected = loom_notify_icon_connect { kind, id, code in NativeTray.shared.receive(kind, id: id, code: code) }
            }
            guard connected else { return nil }
            lastHandler += 1
            handlers[lastHandler] = handler
            return lastHandler
        }
        guard let id else { return nil }
        return PlatformBlockObservation { [weak self] in self?.lock.withLock { self?.handlers[id] = nil } }
    }

    func add(id: UInt32, icon: String?, tooltip: String, menu: TrayMenu) -> Bool {
        loom_notify_icon_post(loom_notify_icon_add, id, icon ?? "", tooltip, menu.entries, menu.entries.count, menu.text, menu.text.count)
    }

    func modify(id: UInt32, icon: String?, tooltip: String, menu: TrayMenu) -> Bool {
        loom_notify_icon_post(loom_notify_icon_modify, id, icon ?? "", tooltip, menu.entries, menu.entries.count, menu.text, menu.text.count)
    }

    func remove(id: UInt32) { loom_notify_icon_remove(id) }

    private func receive(_ kind: UInt32, id: UInt32, code: UInt32) {
        let notice: TrayNotice
        switch kind {
        case 1: notice = .activated(id)
        case 2: notice = .secondary(id)
        case 3: notice = .command(id, code)
        case 4: notice = .taskbarCreated
        default: notice = .shellLost
        }
        WindowsPlatform.onMain { [self] in
            for handler in lock.withLock({ handlers.sorted { $0.key < $1.key }.map(\.value) }) { handler(notice) }
        }
    }
}
#endif
