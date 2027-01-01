#if os(Linux) || os(Windows)
import CLoomHost
import Foundation
import PlatformServices

public final class HostStatusItem: PlatformStatusItem {
    private final class Slot {
        weak var item: HostStatusItem?
        let owner: ObjectIdentifier

        init(_ item: HostStatusItem) { (self.item, owner) = (item, ObjectIdentifier(item)) }
    }

    private static let lock = NSLock()
    private static var items: [UInt32: Slot] = [:]

    private let connection: UInt32
    private let deliver: (@escaping () -> Void) -> Void
    private let state = NSLock()
    private var icon = "", tooltip = ""
    private var menu: [PlatformStatusMenuItem] = []
    private var isRemoved = false

    public var onActivate: (() -> Void)?
    public var onSecondaryActivate: (() -> Void)?
    public var onMenuAction: ((String) -> Void)?

    package init(connection: UInt32 = 0, deliver: @escaping (@escaping () -> Void) -> Void) {
        (self.connection, self.deliver) = (connection, deliver)
        guard connection != 0 else { return }
        Self.lock.withLock { Self.items[connection] = Slot(self) }
        update {}
    }

    deinit { remove() }

    public static func connect(deliver: @escaping (@escaping () -> Void) -> Void) -> (() -> PlatformStatusItem)? {
        let connection = loom_tray_connect { connection, kind, name in
            let item = HostStatusItem.lock.withLock {
                kind == 5 ? HostStatusItem.items.removeValue(forKey: connection)?.item : HostStatusItem.items[connection]?.item
            }
            item?.receive(kind, name: name.length == 0 ? "" : String(decoding: Data(bytes: name.data, count: name.length), as: UTF8.self))
        }
        return connection == 0 ? nil : { HostStatusItem(connection: connection, deliver: deliver) }
    }

    public func setIcon(_ icon: PlatformStatusIcon?) { update { self.icon = icon?.name ?? "" } }
    public func setTooltip(_ tooltip: String?) { update { self.tooltip = tooltip ?? "" } }
    public func setMenu(_ menu: [PlatformStatusMenuItem]) { update { self.menu = menu } }

    public func remove() {
        let isFirst = state.withLock {
            defer { isRemoved = true }
            return !isRemoved
        }
        guard isFirst else { return }
        let isOwner = Self.lock.withLock {
            guard Self.items[connection]?.owner == ObjectIdentifier(self) else { return false }
            Self.items[connection] = nil
            return true
        }
        if isOwner { loom_tray_withdraw(connection) }
    }

    private func update(_ change: () -> Void) {
        let shown: (icon: String, tooltip: String, menu: [PlatformStatusMenuItem])? = state.withLock {
            guard !isRemoved else { return nil }
            change()
            return (icon, tooltip, menu)
        }
        guard let shown, connection != 0 else { return }
        let (entries, text) = Self.pack(shown.menu)
        _ = loom_tray_publish_menu(connection, "telegram", "Telegram", shown.icon, shown.tooltip, entries, entries.count, text, text.count)
    }

    package static func pack(_ menu: [PlatformStatusMenuItem]) -> (entries: [LoomTrayEntry], text: [UInt8]) {
        var entries: [LoomTrayEntry] = [], text: [UInt8] = []
        func append(_ value: String) -> LoomTrayString {
            let start = text.count
            text.append(contentsOf: value.utf8)
            return LoomTrayString(start: start, end: text.count)
        }
        func visit(_ rows: [PlatformStatusMenuItem]) {
            for row in rows {
                let name = append(row.id)
                let key = row.id.utf8.allSatisfy { $0 < 128 } ? name : append(row.id.precomposedStringWithCanonicalMapping)
                entries.append(LoomTrayEntry(children: row.children.count, name: name, key: key, label: append(row.title),
                                             separator: row.isSeparator, checked: row.isChecked, enabled: row.isEnabled))
                visit(row.children)
            }
        }
        visit(menu)
        return (entries, text)
    }

    package func receive(_ kind: UInt32, name: String = "") {
        guard (2 ... 4).contains(kind) else { return }
        deliver {
            guard self.state.withLock({ !self.isRemoved }) else { return }
            switch kind {
            case 2: self.onActivate?()
            case 3: self.onSecondaryActivate?()
            default: self.onMenuAction?(name)
            }
        }
    }
}
#endif
