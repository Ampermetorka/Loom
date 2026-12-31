import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostPortalBus: PortalBus, PortalWorkspaceBus, PortalLocationBus, PortalInhibitBus, PortalCameraBus, PortalAppearanceBus, PortalGlobalShortcutsBus, PortalMemoryBus, PortalNetworkBus, PortalProxyBus, PortalContrastBus, PortalScreenCastBus, @unchecked Sendable {
    private static let shared = HostPortalBus()

    private let lock = NSLock()
    private let post: ((UInt32) -> Void)?
    private var name = ""
    private var isConnected = false
    private var hasHighContrast = false
    private let replies = HostReplies<LoomPortalEvent>()
    private let events = HostEventObservers<LoomPortalEvent>()
    private let settings = HostEventObservers<LoomPortalEvent>()

    init(connected: Bool = false, post: ((UInt32) -> Void)? = nil) {
        self.isConnected = connected
        self.post = post
    }

    public static func connect() -> HostPortalBus? {
        loom_portal_connect { HostPortalBus.shared.receive($0) } ? shared : nil
    }

    public var uniqueName: String { lock.withLock { name } }
    public var observationCount: Int { events.count }
    var highContrast: Bool { lock.withLock { hasHighContrast } }
    var pendingReplyCount: Int { replies.count }

    public func onResponse(handle: String, _ handler: @escaping (PortalFileChooserResponse) -> Void) -> PlatformObservation {
        events.add { if $0.kind == .chosen, $0.string == handle { handler(PortalFileChooserResponse(code: $0.code, uris: $0.texts)) } }
    }

    public func onResponse(handle: String, _ handler: @escaping (UInt32) -> Void) -> PlatformObservation {
        events.add { if $0.kind == .answered, $0.string == handle { handler($0.code) } }
    }

    public func onLocation(session: String, _ handler: @escaping (PortalLocationUpdate) -> Void) -> PlatformObservation {
        events.add {
            guard $0.kind == .moved, $0.string == session else { return }
            let place = $0.place
            handler(PortalLocationUpdate(latitude: place.latitude, longitude: place.longitude, altitude: place.altitude.known ? place.altitude.value : nil,
                                         accuracy: place.accuracy, speed: place.speed.known ? place.speed.value : nil,
                                         heading: place.heading.known ? place.heading.value : nil,
                                         seconds: place.dated ? place.seconds : nil, microseconds: place.dated ? place.microseconds : nil))
        }
    }

    public func onSessionClosed(session: String, _ handler: @escaping () -> Void) -> PlatformObservation {
        events.add { if $0.kind == .closed, $0.string == session { handler() } }
    }

    public func onResponse(handle: String, _ handler: @escaping (PortalShortcutResponse) -> Void) -> PlatformObservation {
        events.add {
            if $0.kind == .answered, $0.string == handle {
                handler(PortalShortcutResponse(code: $0.code, session: $0.session.map { String(cString: $0) }, shortcuts: $0.shortcuts))
            }
        }
    }

    public func onSignal(_ handler: @escaping (PortalShortcutSignal) -> Void) -> PlatformObservation {
        guard let observation = lock.withLock({ isConnected ? events.add { event in
            let session = event.session.map { String(cString: $0) } ?? ""
            switch event.kind {
            case .closed: handler(.closed(session: event.string))
            case .pressed: handler(.activated(session: session, id: event.string))
            case .released: handler(.deactivated(session: session, id: event.string))
            case .shortcutsChanged: handler(.changed(session: event.string, shortcuts: event.shortcuts ?? []))
            case .restarted, .lost: handler(.serviceLost)
            default: break
            }
        } : nil }) else {
            handler(.serviceLost)
            return PlatformBlockObservation {}
        }
        return observation
    }

    public func onLowMemoryWarning(_ handler: @escaping (UInt8) -> Void) -> PlatformObservation {
        settings.add { if $0.kind == .lowMemory { handler(UInt8(clamping: $0.code)) } }
    }

    public func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation {
        guard let observation = lock.withLock({ isConnected ? events.add { if $0.kind == .restarted || $0.kind == .lost { handler() } } : nil }) else {
            handler()
            return PlatformBlockObservation {}
        }
        return observation
    }

    public func send(_ request: PortalFileChooserRequest, reply: @escaping (String?) -> Void) {
        askHandle(reply) { id in
            let rows = request.options.flatMap { name, option -> [(LoomPortalOptionKind, String, String, Bool)] in
                switch option {
                case let .string(text): [(.text, name, text, false)]
                case let .flag(on): [(.flag, name, "", on)]
                case let .path(bytes): [(.path, name, String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self), false)]
                case let .filters(filters):
                    filters.flatMap { [(.filter, $0.name, "", false)] + $0.rules.map {
                        switch $0 { case let .glob(p): (.glob, "", p, false); case let .mimeType(t): (.mimeType, "", t, false) }
                    } }
                }
            }
            func sendOptions(_ options: [LoomPortalOption]) {
                guard options.count < rows.count else { return loom_portal_post(id, request.method.rawValue, request.parent, request.title, options, options.count) }
                let row = rows[options.count]
                row.1.withCString { name in row.2.withCString { sendOptions(options + [LoomPortalOption(kind: row.0, name: name, text: $0, flag: row.3)]) } }
            }
            sendOptions([])
        }
    }

    public func createSession(token: String, accuracy: UInt32, reply: @escaping (String?) -> Void) { askHandle(reply) { loom_portal_create_session($0, token, accuracy) } }
    public func start(session: String, token: String, reply: @escaping (String?) -> Void) { askHandle(reply) { loom_portal_start_session($0, session, token) } }
    public func inhibitIdle(token: String, reason: String, reply: @escaping (String?) -> Void) { askHandle(reply) { loom_portal_inhibit($0, token, reason) } }
    public func accessCamera(token: String, reply: @escaping (String?) -> Void) { askHandle(reply) { loom_portal_access_camera($0, token) } }
    public func makeGlobalShortcuts(sessionEvents: DesktopSessionEvents) -> PortalGlobalShortcuts { PortalGlobalShortcuts(bus: self, sessionEvents: sessionEvents, deliver: HostMainQueue.async) }
    public func createSession(token: String, sessionToken: String, reply: @escaping (String?) -> Void) { askHandle(reply) { loom_portal_create_shortcuts($0, token, sessionToken) } }
    public func bind(session: String, shortcut: PortalShortcut, parent: String, token: String, reply: @escaping (String?) -> Void) {
        askHandle(reply) { loom_portal_bind_shortcut($0, session, shortcut.id, shortcut.description, shortcut.preferredTrigger ?? "", parent, token) }
    }

    public func readNetworkStatus(_ reply: @escaping (PortalNetworkStatus?) -> Void) {
        ask({
            reply($0.code == 0 ? PortalNetworkStatus(isAvailable: $0.network.available, isMetered: $0.network.metered, connectivity: $0.network.connectivity) : nil)
            HostMainQueue.wake()
        }) { loom_portal_network($0) }
    }

    public func availableSourceTypes(reply: @escaping (UInt32?) -> Void) {
        ask({ reply($0.code == 0 ? $0.value : nil); HostMainQueue.wake() }) { loom_portal_screencast($0) }
    }

    public func onNetworkChange(_ handler: @escaping () -> Void) -> PlatformObservation { settings.add { if $0.kind == .networkChanged { handler() } } }
    public func lookUpProxies(for uri: String, _ reply: @escaping @Sendable (PortalProxyReply) -> Void) {
        ask({ reply($0.code == 0 ? .proxies($0.texts) : $0.code == 1 ? .missing : .failed) }) { loom_portal_proxies($0, uri) }
    }

    public func read(_ reply: @escaping (PortalAppearanceSnapshot?) -> Void) {
        ask({
            let a = $0.appearance
            reply($0.code == 0 ? PortalAppearanceSnapshot(colorScheme: Int(a.color_scheme), accentColor: a.has_accent ? PortalRGB(red: a.red, green: a.green, blue: a.blue) : nil, enableAnimations: !a.reduced_motion) : nil)
        }) { loom_portal_appearance($0) }
    }

    public func observe(_ handler: @escaping (PortalAppearanceSignal) -> Void) -> PlatformObservation {
        settings.add { if $0.kind == .appearanceChanged { handler(.changed) } else if $0.kind == .appearanceLost { handler(.invalidated) } }
    }

    func observeContrast(_ handler: @escaping () -> Void) -> PlatformObservation { settings.add { if $0.kind == .contrastChanged { handler() } } }
    public func close(handle: String) { loom_portal_close(handle) }
    public func close(request: String) { loom_portal_close(request) }
    public func close(session: String) { loom_portal_close(session) }
    public func openURI(_ uri: String) -> Bool { loom_portal_open_uri(uri) }
    public func openFile(_ path: String) -> Bool { loom_portal_open_file(path, false) }
    public func openDirectory(containing path: String) { _ = loom_portal_open_file(path, true) }
    public func showItems(_ uris: [String]) -> Bool { loom_portal_show_items(uris.joined(separator: "\n")) }

    private static func failedEvent() -> LoomPortalEvent {
        var event = LoomPortalEvent()
        event.kind = .replied
        event.code = .max
        return event
    }

    private func askHandle(_ reply: @escaping (String?) -> Void, _ send: (UInt32) -> Void) {
        ask({ reply($0.text.map { String(cString: $0) }) }, send)
    }

    private func ask(_ reply: @escaping (LoomPortalEvent) -> Void, _ send: (UInt32) -> Void) {
        guard let id = lock.withLock({ isConnected ? replies.add(reply) : nil }) else {
            reply(Self.failedEvent())
            HostMainQueue.wake()
            return
        }
        if let post { post(id) } else { send(id) }
    }

    func receive(_ event: LoomPortalEvent) {
        switch event.kind {
        case .connected: lock.withLock { (name, isConnected) = (event.string, true) }
        case .replied: replies.answer(event.id, event)
        case .contrastChanged: lock.withLock { hasHighContrast = event.code == 1 }; settings.notify(event)
        case .lost:
            let pending = lock.withLock {
                isConnected = false
                return replies.removeAll()
            }
            events.notify(event)
            let failed = Self.failedEvent()
            pending.forEach { $0(failed) }
            if !pending.isEmpty { HostMainQueue.wake() }
        case .lowMemory, .appearanceChanged, .networkChanged, .appearanceLost: settings.notify(event)
        default: events.notify(event)
        }
    }
}

private extension LoomPortalEvent {
    var string: String { text.map { String(cString: $0) } ?? "" }
    var shortcuts: [PortalBoundShortcut]? {
        items.data == nil ? nil : (0..<items.length).map {
            let item = loom_portal_item(items, $0)
            return PortalBoundShortcut(id: String(cString: item.text), triggerDescription: item.trigger.map { String(cString: $0) })
        }
    }
    var texts: [String] { shortcuts?.map(\.id) ?? [] }
}

public final class HostStatusItem: PlatformStatusItem {
    private final class Slot {
        let id: UInt64
        weak var item: HostStatusItem?
        init(id: UInt64, item: HostStatusItem) {
            self.id = id
            self.item = item
        }
    }

    private static let lock = NSLock()
    private static var nextID: UInt64 = 0
    private static var items: [UInt32: Slot] = [:]

    private let connection: UInt32
    private let instanceID: UInt64
    private let id: String
    private let title: String
    private let stateLock = NSLock()
    private var icon: PlatformStatusIcon?
    private var tooltip: String?
    private var menu: [PlatformStatusMenuItem] = []
    private var removed = false

    public var onActivate: (() -> Void)?
    public var onSecondaryActivate: (() -> Void)?
    public var onMenuAction: ((String) -> Void)?
    public var onMenuOpen: (() -> [PlatformStatusMenuItem])?

    init(connection: UInt32 = 0, id: String = "telegram", title: String = "Telegram") {
        self.connection = connection
        self.id = id
        self.title = title
        self.instanceID = Self.lock.withLock {
            Self.nextID &+= 1
            return Self.nextID
        }
        if connection != 0 {
            Self.lock.withLock { Self.items[connection] = Slot(id: instanceID, item: self) }
            publish(icon: "", tooltip: "", menu: [])
        }
    }

    deinit { remove() }

    public static func connect() -> (() -> PlatformStatusItem)? {
        let connection = loom_tray_connect { connection, kind, name in
            let item = HostStatusItem.lock.withLock {
                kind == 5 ? HostStatusItem.items.removeValue(forKey: connection)?.item : HostStatusItem.items[connection]?.item
            }
            let text = name.length == 0 ? "" : String(decoding: Data(bytes: name.data, count: name.length), as: UTF8.self)
            item?.receive(kind, name: text)
        }
        guard connection != 0 else { return nil }
        return { HostStatusItem(connection: connection) }
    }

    public func setIcon(_ icon: PlatformStatusIcon?) { update { self.icon = icon } }
    public func setTooltip(_ tooltip: String?) { update { self.tooltip = tooltip } }
    public func setMenu(_ menu: [PlatformStatusMenuItem]) { update { self.menu = menu } }

    public func remove() {
        let active = stateLock.withLock {
            guard !removed else { return false }
            removed = true
            return true
        }
        guard active, connection != 0 else { return }
        let owned = Self.lock.withLock { () -> Bool in
            guard Self.items[connection]?.id == instanceID else { return false }
            Self.items[connection] = nil
            return true
        }
        if owned { loom_tray_withdraw(connection) }
    }

    private func update(_ mutate: () -> Void) {
        let snapshot: (icon: String, tooltip: String, menu: [PlatformStatusMenuItem])? = stateLock.withLock {
            guard !removed else { return nil }
            mutate()
            return (icon?.name ?? "", tooltip ?? "", menu)
        }
        guard let snapshot, connection != 0 else { return }
        publish(icon: snapshot.icon, tooltip: snapshot.tooltip, menu: snapshot.menu)
    }

    private func publish(icon: String, tooltip: String, menu: [PlatformStatusMenuItem]) {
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
        _ = loom_tray_publish_menu(connection, id, title, icon, tooltip, entries, entries.count, text, text.count)
    }

    func receive(_ kind: UInt32, name: String = "") {
        guard kind == 2 || kind == 3 || kind == 4 else { return }
        HostMainQueue.async {
            guard !self.stateLock.withLock({ self.removed }) else { return }
            switch kind {
            case 2: self.onActivate?()
            case 3: self.onSecondaryActivate?()
            case 4: self.onMenuAction?(name)
            default: break
            }
        }
    }
}

public final class HostMediaControls: PlatformMediaControls {
    private static let lock = NSRecursiveLock()
    private static var controls: [UInt32: HostMediaControls] = [:]

    private let connection: UInt32
    private let handlers = PlatformMediaCommandHandlers()
    private var cover: PlatformImage?

    init(connection: UInt32 = 0) { self.connection = connection }

    public static func connect() -> HostMediaControls? {
        lock.withLock {
            let connection = loom_player_connect { event in
                HostMediaControls.lock.withLock { HostMediaControls.controls[event.connection] }?.receive(event)
            }
            guard connection != 0 else { return nil }
            let item = controls[connection] ?? HostMediaControls(connection: connection)
            controls[connection] = item
            return item
        }
    }

    static func shutdown() {
        loom_player_withdraw(UInt32.max)
        lock.withLock { controls = [:] }
    }

    public func publish(_ item: PlatformNowPlaying?) {
        guard let item else {
            Self.lock.withLock { cover = nil }
            if connection != 0 { loom_player_withdraw(connection) }
            return
        }
        let picture: (fresh: Bool, width: UInt32, height: UInt32, pixels: [UInt8]) = Self.lock.withLock {
            guard item.artwork != cover else { return (false, 0, 0, []) }
            cover = item.artwork
            guard let artwork = item.artwork, artwork.width > 0, artwork.height > 0, max(artwork.width, artwork.height) <= 4096,
                  artwork.width <= 4 * 1024 * 1024 / artwork.height, let pixels = artwork.pixels?.premultipliedRGBA else { return (true, 0, 0, []) }
            return (true, UInt32(artwork.width), UInt32(artwork.height), [UInt8](pixels))
        }
        guard connection != 0 else { return }
        let title = [UInt8](item.title.utf8)
        let artist = item.artist.map { [UInt8]($0.utf8) } ?? []
        let identity: [UInt8] = item.trackIdentity.map {
            let u = $0.uuid
            return [u.0, u.1, u.2, u.3, u.4, u.5, u.6, u.7, u.8, u.9, u.10, u.11, u.12, u.13, u.14, u.15]
        } ?? []
        let kind: LoomPlayerKind = item.kind == .video ? .video : .audio
        let state: LoomPlayerState = switch item.state {
        case .playing: .playing
        case .paused: .paused
        case .stopped: .stopped
        }
        _ = loom_player_post(connection, title, title.count, item.artist != nil, artist, artist.count, kind, state,
                             item.duration, item.elapsed, item.rate, item.trackIdentity != nil, identity, identity.count,
                             picture.fresh, picture.width, picture.height, picture.pixels, picture.pixels.count)
    }

    public func setAvailable(_ commands: PlatformMediaCommands) {
        guard connection != 0 else { return }
        _ = loom_player_set_available(connection, commands.contains(.nextTrack), commands.contains(.previousTrack), commands.contains(.seek))
    }

    public func observeCommands(_ handler: @escaping (PlatformMediaCommand) -> Bool) -> PlatformObservation { handlers.add(handler) }

    func receive(_ event: LoomPlayerEvent) {
        if event.kind == .lost {
            Self.lock.withLock {
                cover = nil
                Self.controls[connection] = nil
            }
            return
        }
        let command: PlatformMediaCommand? = switch event.kind {
        case .play: .play
        case .pause: .pause
        case .togglePlayPause: .togglePlayPause
        case .nextTrack: .nextTrack
        case .previousTrack: .previousTrack
        case .seek: .seek(event.seconds)
        case .lost: nil
        }
        if let command { HostMainQueue.async { _ = self.handlers.send(command) } }
    }
}

public final class HostNotificationBus: DesktopNotificationBus {
    private static let lock = NSRecursiveLock()
    private static var buses: [UInt32: HostNotificationBus] = [:]

    private let connection: UInt32
    private let post: ((UInt32) -> Bool)?
    private var isConnected: Bool
    private let replies = HostReplies<LoomNotificationEvent>()
    private let observers = HostEventObservers<DesktopNotificationSignal>()

    init(connection: UInt32 = 0, connected: Bool = true, post: ((UInt32) -> Bool)? = nil) {
        self.connection = connection
        self.isConnected = connected
        self.post = post
    }

    public static func connect() -> HostNotificationBus? {
        lock.withLock {
            let connection = loom_notifications_connect { event in
                HostNotificationBus.lock.withLock { HostNotificationBus.buses[event.connection] }?.receive(event)
            }
            guard connection != 0 else { return nil }
            let bus = buses[connection] ?? HostNotificationBus(connection: connection)
            buses[connection] = bus
            return bus
        }
    }

    var pendingReplyCount: Int { replies.count }

    public func observe(_ handler: @escaping (DesktopNotificationSignal) -> Void) -> PlatformObservation { observers.add(handler) }
    public func capabilities(_ reply: @escaping ([String]?) -> Void) {
        ask({ event in reply(event.names.data.map { data in (0..<event.names.length).map { String(cString: data[$0].text) } }) }) { loom_notifications_capabilities(connection, $0) }
    }
    public func isInhibited(_ reply: @escaping (Bool?) -> Void) { ask({ reply($0.known ? $0.inhibited : nil) }) { loom_notifications_inhibited(connection, $0) } }
    public func notify(_ call: DesktopNotificationCall, replaces: UInt32, reply: @escaping (UInt32?) -> Void) {
        ask({ reply($0.shown == 0 ? nil : $0.shown) }) { send(call, id: $0, replaces: replaces) }
    }
    public func close(id: UInt32) { loom_notifications_close(connection, id) }

    private func ask(_ reply: @escaping (LoomNotificationEvent) -> Void, _ send: (UInt32) -> Bool) {
        guard let id = Self.lock.withLock({ isConnected ? replies.add(reply) : nil }) else {
            reply(LoomNotificationEvent())
            HostMainQueue.wake()
            return
        }
        let sent = post?(id) ?? send(id)
        if !sent {
            replies.answer(id, LoomNotificationEvent())
            HostMainQueue.wake()
        }
    }

    private func send(_ call: DesktopNotificationCall, id: UInt32, replaces: UInt32) -> Bool {
        var remaining = call.hints.makeIterator()
        func postCall(_ actions: [LoomNotificationAction], _ hints: [LoomNotificationHint]) -> Bool {
            let index = actions.count * 2
            if index + 1 < call.actions.count {
                return call.actions[index].withCString { key in call.actions[index + 1].withCString { postCall(actions + [LoomNotificationAction(key: key, title: $0)], hints) } }
            }
            if let (name, hint) = remaining.next() {
                return name.withCString { key in
                    switch hint {
                    case let .flag(on): postCall(actions, hints + [LoomNotificationHint(name: key, text: nil, flag: on)])
                    case let .string(text): text.withCString { postCall(actions, hints + [LoomNotificationHint(name: key, text: $0, flag: false)]) }
                    }
                }
            }
            return loom_notifications_post(connection, id, replaces, call.summary, call.body, "", actions, actions.count, hints, hints.count)
        }
        return postCall([], [])
    }

    func receive(_ event: LoomNotificationEvent) {
        let text = event.text.map { String(cString: $0) } ?? ""
        switch event.kind {
        case .capabilities, .inhibited, .shown: replies.answer(event.id, event)
        case .closed: observers.notify(.closed(event.id))
        case .invoked: observers.notify(.invoked(event.id, action: text))
        case .replied: observers.notify(.replied(event.id, text: text))
        case .serverChanged: observers.notify(.serverChanged)
        case .lost:
            let pending = Self.lock.withLock {
                isConnected = false
                Self.buses[connection] = nil
                return replies.removeAll()
            }
            let failed = LoomNotificationEvent()
            pending.forEach { $0(failed) }
            if !pending.isEmpty { HostMainQueue.wake() }
            observers.notify(.serverChanged)
        }
    }
}

public final class HostClipboardBus: DesktopClipboardBus {
    private static let shared = HostClipboardBus()
    private static let calls = NSLock()
    private static var found: [String] = []

    private let observers = HostEventObservers<[String]>()

    private init() {}

    public static func connect() -> HostClipboardBus? {
        signal(SIGPIPE, SIG_IGN)
        return loom_pasteboard_connect({ HostClipboardBus.shared.observers.notify(String(cString: $0).split(separator: "\n").map(String.init)) }) ? shared : nil
    }

    public static func png(_ image: PlatformImage) -> Data? {
        guard let pixels = image.pixels?.premultipliedRGBA, let width = UInt32(exactly: image.width), let height = UInt32(exactly: image.height) else { return nil }
        return calls.withLock { result(loom_pasteboard_encode(width, height, [UInt8](pixels), pixels.count)) }
    }

    public var formats: [String] {
        Self.calls.withLock {
            Self.found = []
            loom_pasteboard_formats { HostClipboardBus.found = String(cString: $0).split(separator: "\n").map(String.init) }
            return Self.found
        }
    }

    public func observeOtherOwners(_ handler: @escaping ([String]) -> Void) -> PlatformObservation { observers.add(handler) }
    public func read(_ format: String, limit: Int) -> Data? { Self.calls.withLock { Self.result(loom_pasteboard_read(format, limit)) } }

    public func offer(_ contents: [DesktopClipboardContent]) -> Bool {
        Self.calls.withLock {
            for content in contents { loom_pasteboard_give(content.format, [UInt8](content.data), content.data.count) }
            return loom_pasteboard_offer()
        }
    }

    public func release() { _ = offer([]) }

    private static func result(_ size: Int64) -> Data? {
        guard let size = Int(exactly: size), size >= 0 else { return nil }
        var bytes = [UInt8](repeating: 0, count: size)
        return loom_pasteboard_take(&bytes, size) ? Data(bytes) : nil
    }
}
