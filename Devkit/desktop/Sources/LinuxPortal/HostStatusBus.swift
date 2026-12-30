import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostStatusBus: StatusNotifierBus {
    private static let lock = NSLock()
    static let calls = DispatchQueue(label: "loom.tray")
    private static var connected: HostStatusBus?

    private let observers = HostEventObservers<StatusNotifierEvent>()
    private let publishItem: (StatusNotifierItemDescriptor, [LoomTrayEntry], [UInt8]) -> Void
    private let registerItem: () -> Bool
    private let withdrawItem: () -> Void

    init(
        publishItem: @escaping (StatusNotifierItemDescriptor, [LoomTrayEntry], [UInt8]) -> Void = { item, entries, text in
            loom_tray_publish_menu(item.id, item.title, item.iconName ?? "", item.tooltip, entries, entries.count, text, text.count)
        },
        registerItem: @escaping () -> Bool = { loom_tray_register() },
        withdrawItem: @escaping () -> Void = { loom_tray_withdraw() }
    ) {
        self.publishItem = publishItem
        self.registerItem = registerItem
        self.withdrawItem = withdrawItem
    }

    static var current: HostStatusBus? { lock.withLock { connected } }

    public static func connect() -> HostStatusBus? {
        connect {
            loom_tray_connect { kind, name in
                HostStatusBus.current?.receive(kind, name: String(decoding: Data(bytes: name.data, count: name.length), as: UTF8.self))
            }
        }
    }

    static func connect(using open: () -> Bool, make: () -> HostStatusBus = { HostStatusBus() }) -> HostStatusBus? {
        lock.withLock {
            if let connected { return connected }
            let bus = make()
            guard open() else { return nil }
            connected = bus
            return bus
        }
    }

    public func observe(_ handler: @escaping (StatusNotifierEvent) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    public func register(_ item: StatusNotifierItemDescriptor, reply: @escaping (Bool) -> Void) {
        Self.calls.async {
            guard Self.current === self else {
                HostMainQueue.async { reply(false) }
                return
            }
            self.publish(item)
            let accepted = self.registerItem()
            HostMainQueue.async { reply(accepted) }
        }
    }

    public func update(_ item: StatusNotifierItemDescriptor) {
        Self.calls.async {
            guard Self.current === self else { return }
            self.publish(item)
        }
    }

    public func remove() {
        Self.calls.async {
            guard Self.current === self else { return }
            self.withdrawItem()
        }
    }

    private func publish(_ item: StatusNotifierItemDescriptor) {
        var entries: [LoomTrayEntry] = []
        var text: [UInt8] = []
        entries.reserveCapacity(item.menu.count)
        text.reserveCapacity(item.menu.count * 16)
        func append(_ value: String) -> LoomTrayString {
            let start = text.count
            text.append(contentsOf: value.utf8)
            return LoomTrayString(start: start, end: text.count)
        }
        func key(_ id: String, name: LoomTrayString) -> LoomTrayString {
            if id.utf8.allSatisfy({ $0 < 128 }) { return name }
            let normalized = id.precomposedStringWithCanonicalMapping
            return normalized.utf8.elementsEqual(id.utf8) ? name : append(normalized)
        }
        func label(_ title: String) -> LoomTrayString {
            let underscore = UInt8(ascii: "_")
            guard title.utf8.contains(underscore) else { return append(title) }
            guard title.utf8.allSatisfy({ $0 < 128 }) else {
                return append(title.replacingOccurrences(of: "_", with: "__"))
            }
            let start = text.count
            for byte in title.utf8 {
                text.append(byte)
                if byte == underscore { text.append(byte) }
            }
            return LoomTrayString(start: start, end: text.count)
        }
        func visit(_ menu: [PlatformStatusMenuItem]) {
            for row in menu {
                let name = append(row.id)
                entries.append(LoomTrayEntry(children: row.children.count, name: name,
                    key: key(row.id, name: name), label: label(row.title),
                    separator: row.isSeparator, checked: row.isChecked, enabled: row.isEnabled))
                visit(row.children)
            }
        }
        visit(item.menu)
        publishItem(item, entries, text)
    }

    func receive(_ kind: UInt32, name: String = "") {
        if kind == 5 {
            Self.lock.withLock {
                if Self.connected === self { Self.connected = nil }
            }
        }
        let event: StatusNotifierEvent? = switch kind {
        case 0: .watcherAvailable
        case 1, 5: .watcherLost
        case 2: .activated
        case 3: .secondaryActivated
        case 4: .menuItem(name)
        default: nil
        }
        guard let event else { return }
        HostMainQueue.async { self.observers.notify(event) }
    }
}
