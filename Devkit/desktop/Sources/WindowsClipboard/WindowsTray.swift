#if LOOM_PLATFORM_SERVICES
import CLoomHost
import Foundation
import HostInput
import PlatformServices
import PlatformWindows

struct TrayMenu {
    var entries: [LoomNotifyIconEntry] = []
    var text: [UInt8] = []
}

enum TrayNotice: Equatable {
    case activated(UInt32)
    case secondary(UInt32)
    case command(UInt32, UInt32)
    case taskbarCreated
    case shellLost
}

protocol TrayOwner: AnyObject {
    func observe(_ handler: @escaping (TrayNotice) -> Void) -> PlatformObservation?
    func add(id: UInt32, icon: String?, tooltip: String, menu: TrayMenu) -> Bool
    func modify(id: UInt32, icon: String?, tooltip: String, menu: TrayMenu) -> Bool
    func remove(id: UInt32)
}

final class WindowsTray: WindowsTrayTransport {
    static let maxID: UInt32 = 0xFFFF

    private let owner: TrayOwner
    private let lock = NSLock()
    private let observers = HostEventObservers<WindowsTrayEvent>()
    private var owned = Set<UInt32>()
    private var listening: PlatformObservation?

    var isListening: Bool { lock.withLock { listening != nil } }

    init(owner: TrayOwner) {
        self.owner = owner
    }

    deinit {
        for id in lock.withLock({ owned }) { owner.remove(id: id) }
        listening?.cancel()
    }

    func add(_ item: WindowsTrayIconDescriptor, reply: @escaping (Bool) -> Void) {
        guard item.id <= WindowsTray.maxID, listen() else { return reply(false) }
        lock.withLock { _ = owned.insert(item.id) }
        let accepted = owner.add(id: item.id, icon: item.iconName, tooltip: item.tooltip, menu: WindowsTray.menu(item.menu, commands: item.commands))
        if !accepted { lock.withLock { _ = owned.remove(item.id) } }
        reply(accepted)
    }

    func modify(_ item: WindowsTrayIconDescriptor) {
        guard lock.withLock({ owned.contains(item.id) }) else { return }
        _ = owner.modify(id: item.id, icon: item.iconName, tooltip: item.tooltip, menu: WindowsTray.menu(item.menu, commands: item.commands))
    }

    func remove(id: UInt32) {
        guard lock.withLock({ owned.remove(id) != nil }) else { return }
        owner.remove(id: id)
    }

    func observe(_ handler: @escaping (WindowsTrayEvent) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    static func menu(_ items: [PlatformStatusMenuItem], commands: [WindowsTrayMenuCommand]) -> TrayMenu {
        var byItem: [String: UInt32] = [:]
        for command in commands where byItem[command.itemID] == nil { byItem[command.itemID] = command.commandID }
        var menu = TrayMenu()
        func visit(_ items: [PlatformStatusMenuItem], depth: UInt32) {
            for item in items {
                let start = menu.text.count
                menu.text.append(contentsOf: item.title.utf8)
                menu.entries.append(LoomNotifyIconEntry(depth: depth, command: byItem[item.id] ?? 0, start: start, end: menu.text.count,
                                                        separator: item.isSeparator, checked: item.isChecked, enabled: item.isEnabled))
                visit(item.children, depth: depth + 1)
            }
        }
        visit(items, depth: 0)
        return menu
    }

    private func listen() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if listening != nil { return true }
        listening = owner.observe { [weak self] notice in self?.receive(notice) }
        return listening != nil
    }

    private func receive(_ notice: TrayNotice) {
        let (id, event): (UInt32?, WindowsTrayEvent) = switch notice {
        case let .activated(id): (id, .activated)
        case let .secondary(id): (id, .secondaryActivated)
        case let .command(id, command): (id, .menuCommand(command))
        case .taskbarCreated: (nil, .taskbarCreated)
        case .shellLost: (nil, .shellLost)
        }
        if let id, !lock.withLock({ owned.contains(id) }) { return }
        observers.notify(event)
    }
}

final class StatusItems {
    private let lock = NSLock()
    private let owner: TrayOwner
    private let title: String
    private var next: UInt32 = 1

    init(owner: TrayOwner, title: String) {
        self.owner = owner
        self.title = title
    }

    func make() -> PlatformStatusItem? {
        let id = lock.withLock { () -> UInt32? in
            guard next <= WindowsTray.maxID else { return nil }
            defer { next += 1 }
            return next
        }
        return id.flatMap { id in
            let transport = WindowsTray(owner: owner)
            let item = WindowsStatusItem(transport: transport, id: id, title: title)
            return transport.isListening ? item : nil
        }
    }
}
#endif
