import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostPortalBus: PortalWorkspaceBus, PortalInhibitBus, PortalCameraBus, PortalGlobalShortcutsBus, PortalMemoryBus, PortalNetworkBus, PortalProxyBus, PortalScreenCastBus, @unchecked Sendable {
    static let shared = HostPortalBus()

    private let lock = NSLock()
    private let post: ((UInt32) -> Void)?
    private var name = ""
    private var isConnected = false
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
    var pendingReplyCount: Int { replies.count }

    public func onResponse(handle: String, _ handler: @escaping (UInt32) -> Void) -> PlatformObservation {
        events.add { if $0.kind == .answered, $0.string == handle { handler($0.code) } }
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

    func observeAppearance(_ handler: @escaping () -> Void) -> PlatformObservation {
        settings.add { if $0.kind == .appearanceChanged { handler() } }
    }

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

    @discardableResult
    func ask(_ reply: @escaping (LoomPortalEvent) -> Void, _ send: (UInt32) -> Void) -> UInt32? {
        guard let id = lock.withLock({ isConnected ? replies.add(reply) : nil }) else {
            reply(Self.failedEvent())
            HostMainQueue.wake()
            return nil
        }
        if let post { post(id) } else { send(id) }
        return id
    }

    func cancelReply(_ id: UInt32) -> Bool {
        replies.remove(id) != nil
    }

    func receive(_ event: LoomPortalEvent) {
        switch event.kind {
        case .connected: lock.withLock { (name, isConnected) = (event.string, true) }
        case .replied: replies.answer(event.id, event)
        case .lost:
            let pending = lock.withLock {
                isConnected = false
                return replies.removeAll()
            }
            events.notify(event)
            let failed = Self.failedEvent()
            pending.forEach { $0(failed) }
            if !pending.isEmpty { HostMainQueue.wake() }
        case .lowMemory, .appearanceChanged, .networkChanged: settings.notify(event)
        default: events.notify(event)
        }
    }
}

public final class HostLocation: PlatformLocation {
    private let bus: HostPortalBus
    private let deliver: (@escaping () -> Void) -> Void
    private let cancelRequest: (UInt32) -> Void

    init(bus: HostPortalBus, deliver: @escaping (@escaping () -> Void) -> Void = HostMainQueue.async, cancel: @escaping (UInt32) -> Void = loom_portal_cancel) {
        self.bus = bus
        self.deliver = deliver
        self.cancelRequest = cancel
    }

    public func requestFix(accuracy: PlatformLocationAccuracy, completion: @escaping (Result<PlatformLocationFix, PlatformLocationError>) -> Void) -> PlatformObservation {
        let pending = PendingLocationRequest<Result<PlatformLocationFix, PlatformLocationError>>(onMain: deliver, completion: completion)
        let level: UInt32 = accuracy == .street ? 4 : 3
        let id = bus.ask({ event in pending.finish(Self.result(from: event)) }) { loom_portal_location($0, level) }
        return PlatformBlockObservation { [weak bus, cancelRequest] in
            pending.cancel()
            if let id, bus?.cancelReply(id) == true { cancelRequest(id) }
        }
    }

    static func result(from event: LoomPortalEvent) -> Result<PlatformLocationFix, PlatformLocationError> {
        switch event.code {
        case 0:
            let place = event.place
            let date = place.dated ? Date(timeIntervalSince1970: Double(place.seconds) + Double(min(place.microseconds, 999_999)) / 1_000_000) : Date()
            return PlatformLocationFix(
                latitude: place.latitude, longitude: place.longitude, accuracy: place.accuracy,
                altitude: place.altitude.known ? place.altitude.value : nil,
                course: place.heading.known ? place.heading.value : nil,
                speed: place.speed.known ? place.speed.value : nil, date: date
            ).map(Result.success) ?? .failure(.unavailable)
        case 1: return .failure(.denied)
        case 2: return .failure(.disabled)
        default: return .failure(.unavailable)
        }
    }
}

enum HostFilePanels {
    static func make(
        bus: HostPortalBus,
        deliver: @escaping (@escaping () -> Void) -> Void = HostMainQueue.async,
        cancel: @escaping (UInt32) -> Void = loom_portal_cancel
    ) -> DesktopFilePanels {
        func safe(_ text: String?) -> String {
            text.flatMap { $0.utf8.contains(0) ? nil : $0 } ?? ""
        }
        func start<Value>(
            save: Bool, multiple: Bool, directory: Bool, host: PlatformPanelHost,
            title: String?, prompt: String?, folder: URL?, name: String, filters: String,
            panel: DesktopFilePanel<Value>,
            map: @escaping (LoomPortalEvent) -> PlatformPanelResult<Value>
        ) {
            let modal: Bool = switch host { case .floating, .above: false; case .sheet, .modal: true }
            let parent: String = if case let .sheet(window) = host, let window = window as? PortalParentWindow { safe(window.portalIdentifier) } else { "" }
            let id = bus.ask({ event in panel.complete(map(event)) }) { id in
                loom_portal_dialog(id, save, modal, multiple, directory, parent, safe(title), safe(prompt), safe(folder?.absoluteString), name.replacingOccurrences(of: "\0", with: "_"), filters)
            }
            if let id {
                panel.setCancelHandler { [weak bus] in
                    if bus?.cancelReply(id) == true { cancel(id) }
                }
            }
        }
        return DesktopFilePanels(
            deliver: deliver,
            observeParentClose: { ($0 as? PortalParentWindow)?.observeClose($1) },
            startOpen: { request, host, panel in
                let directory = request.canChooseDirectories && !request.canChooseFiles
                let filters = encodeFilters(directory: directory, extensions: request.allowedFileExtensions, contentTypes: request.allowedContentTypeIdentifiers)
                start(save: false, multiple: request.allowsMultipleSelection, directory: directory, host: host,
                      title: request.message, prompt: request.prompt, folder: request.directoryURL, name: "", filters: filters, panel: panel) {
                    filesResult(from: $0, isDirectory: directory)
                }
            },
            startSave: { request, host, panel in
                let filters = encodeFilters(directory: false, extensions: request.allowedFileExtensions, contentTypes: nil)
                start(save: true, multiple: false, directory: false, host: host,
                      title: request.message, prompt: request.prompt, folder: request.directoryURL, name: request.nameFieldStringValue, filters: filters, panel: panel) {
                    fileResult(from: $0)
                }
            }
        )
    }

    static func encodeFilters(directory: Bool, extensions: [String]?, contentTypes: [String]?) -> String {
        guard !directory else { return "" }
        if let extensions {
            return extensions.filter { !$0.contains("\n") && !$0.utf8.contains(0) }.map { "e:" + $0 }.joined(separator: "\n")
        }
        if let contentTypes {
            return contentTypes.map { $0.contains("\n") || $0.utf8.contains(0) ? "t:invalid" : "t:" + $0 }.joined(separator: "\n")
        }
        return ""
    }

    static func filesResult(from event: LoomPortalEvent, isDirectory: Bool) -> PlatformPanelResult<[URL]> {
        switch event.code {
        case 0:
            let urls = event.texts.map { URL(fileURLWithPath: $0, isDirectory: isDirectory) }
            return urls.isEmpty ? .failed : .chosen(urls)
        case 1: return .cancelled
        default: return .failed
        }
    }

    static func fileResult(from event: LoomPortalEvent) -> PlatformPanelResult<URL> {
        switch filesResult(from: event, isDirectory: false) {
        case let .chosen(urls): return urls.count == 1 ? .chosen(urls[0]) : .failed
        case .cancelled: return .cancelled
        case .failed: return .failed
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

public final class HostNotifications: PlatformNotifications {
    private final class Slot {
        weak var center: HostNotifications?
        init(_ center: HostNotifications) { self.center = center }
    }

    enum ServerState {
        case connecting
        case ready
        case unavailable
    }

    private static let lock = NSRecursiveLock()
    private static var centers: [UInt32: Slot] = [:]

    private let connection: UInt32
    private var state: ServerState
    private var supported: Bool
    private var categories: [String: PlatformNotificationReplyAction] = [:]
    private var waitingAuth: [(PlatformNotificationAuthorization) -> Void] = []
    private var records: [UInt64: PlatformDeliveredNotification] = [:]
    private var completions: [UInt64: (Error?) -> Void] = [:]
    private var pendingTickets: [UInt64] = []
    private var deliveredTickets: [UInt64] = []
    private var quitting: PlatformObservation?
    private var hasQuit = false
    private let sendPost: ((LoomNotificationPost, [UInt8], [UInt8]) -> LoomNotificationSendResult)?
    private let removePendingHook: (([UInt8]) -> Void)?
    private let removeDeliveredHook: (([UInt8]) -> Void)?
    private let removeShownHook: (() -> Void)?

    public weak var delegate: PlatformNotificationsDelegate?

    init(
        connection: UInt32 = 0,
        state: ServerState = .connecting,
        sendPost: ((LoomNotificationPost, [UInt8], [UInt8]) -> LoomNotificationSendResult)? = nil,
        removePending: (([UInt8]) -> Void)? = nil,
        removeDelivered: (([UInt8]) -> Void)? = nil,
        removeShown: (() -> Void)? = nil
    ) {
        self.connection = connection
        self.state = state
        self.supported = state != .unavailable
        self.sendPost = sendPost
        self.removePendingHook = removePending
        self.removeDeliveredHook = removeDelivered
        self.removeShownHook = removeShown
    }

    deinit {
        let (waiting, pending, quit) = Self.lock.withLock { () -> ([(PlatformNotificationAuthorization) -> Void], [(Error?) -> Void], PlatformObservation?) in
            if connection != 0, Self.centers[connection]?.center == nil {
                Self.centers[connection] = nil
            }
            let waiting = waitingAuth
            waitingAuth = []
            let pending = completions.sorted { $0.key < $1.key }.map(\.value)
            completions = [:]
            records = [:]
            pendingTickets = []
            deliveredTickets = []
            let quit = quitting
            quitting = nil
            return (waiting, pending, quit)
        }
        quit?.cancel()
        if !waiting.isEmpty || !pending.isEmpty {
            HostMainQueue.async {
                waiting.forEach { $0(.unsupported) }
                pending.forEach { $0(DesktopNotificationError.cancelled) }
            }
        }
    }

    public static func connect() -> HostNotifications? {
        lock.withLock {
            let connection = loom_notifications_connect { event in
                HostNotifications.lock.withLock { HostNotifications.centers[event.connection]?.center }?.receive(event)
            }
            guard connection != 0 else { return nil }
            if let existing = centers[connection]?.center { return existing }
            let center = HostNotifications(connection: connection, state: .connecting)
            centers[connection] = Slot(center)
            return center
        }
    }

    public var isSupported: Bool { Self.lock.withLock { supported } }
    var pendingCompletionCount: Int { Self.lock.withLock { completions.count } }
    var waitingAuthCount: Int { Self.lock.withLock { waitingAuth.count } }
    var recordCount: Int { Self.lock.withLock { records.count } }

    public func setCategories(_ categories: [PlatformNotificationCategory]) {
        Self.lock.withLock {
            limitToThisRun()
            self.categories = [:]
            for category in categories { self.categories[category.identifier] = category.reply }
        }
    }

    public func requestAuthorization(_ completion: @escaping (Bool) -> Void) {
        authorizationStatus { completion($0 == .authorized) }
    }

    public func authorizationStatus(_ completion: @escaping (PlatformNotificationAuthorization) -> Void) {
        let immediate: PlatformNotificationAuthorization? = Self.lock.withLock {
            if hasQuit { return .unsupported }
            switch state {
            case .connecting:
                waitingAuth.append(completion)
                return nil
            case .ready:
                return .authorized
            case .unavailable:
                return .unsupported
            }
        }
        if let immediate { HostMainQueue.async { completion(immediate) } }
    }

    public func soundsEnabled(_ completion: @escaping (Bool) -> Void) {
        requestAuthorization(completion)
    }

    public func post(_ request: PlatformNotificationRequest, completion: ((Error?) -> Void)?) {
        let picture: (width: UInt32, height: UInt32, pixels: [UInt8])
        if let image = request.image, image.width > 0, image.height > 0, max(image.width, image.height) <= 4096,
           image.width <= 4 * 1024 * 1024 / image.height,
           let pixels = image.pixels?.premultipliedRGBA,
           pixels.count == image.width * image.height * 4 {
            picture = (UInt32(image.width), UInt32(image.height), [UInt8](pixels))
        } else {
            picture = (0, 0, [])
        }
        let immediateError: DesktopNotificationError? = Self.lock.withLock {
            guard !hasQuit else { return .cancelled }
            limitToThisRun()
            let reply = request.categoryIdentifier.flatMap { categories[$0] }
            var text: [UInt8] = []
            func pack(_ value: String) -> LoomNotificationRange {
                let start = text.count
                text.append(contentsOf: value.utf8)
                return LoomNotificationRange(start: start, end: text.count)
            }
            func packOptional(_ value: String?) -> (Bool, LoomNotificationRange) {
                guard let value else { return (false, LoomNotificationRange(start: 0, end: 0)) }
                return (true, pack(value))
            }
            let identifier = pack(request.identifier)
            let title = pack(request.title)
            let (hasSubtitle, subtitle) = packOptional(request.subtitle)
            let body = pack(request.body)
            let (hasSound, sound) = packOptional(request.soundName)
            let (hasDismiss, dismiss) = packOptional(request.dismissButtonTitle)
            let hasReply = reply != nil
            let replyTitle = reply.map { pack($0.title) } ?? LoomNotificationRange(start: 0, end: 0)
            let replyPlaceholder = reply.map { pack($0.placeholder) } ?? LoomNotificationRange(start: 0, end: 0)
            let replySubmit = reply.map { pack($0.buttonTitle) } ?? LoomNotificationRange(start: 0, end: 0)
            let account = request.userInfo["accountId"] as? Int64
            var post = LoomNotificationPost(
                has_account: account != nil,
                account: account ?? 0,
                identifier: identifier,
                title: title,
                subtitle: subtitle,
                body: body,
                sound: sound,
                dismiss: dismiss,
                reply_title: replyTitle,
                reply_placeholder: replyPlaceholder,
                reply_submit: replySubmit,
                has_subtitle: hasSubtitle,
                has_sound: hasSound,
                has_dismiss: hasDismiss,
                has_reply: hasReply,
                image_width: picture.width,
                image_height: picture.height
            )
            let result = sendPost?(post, text, picture.pixels)
                ?? loom_notifications_send_bytes(connection, &post, text, text.count, picture.pixels, picture.pixels.count)
            switch result.status {
            case .ok where result.ticket != 0:
                records[result.ticket] = PlatformDeliveredNotification(identifier: request.identifier, userInfo: request.userInfo)
                if let completion { completions[result.ticket] = completion }
                return nil
            case .unavailable:
                return .unavailable
            case .cancelled:
                return .cancelled
            default:
                return .rejected
            }
        }
        if let immediateError, let completion {
            HostMainQueue.async { completion(immediateError) }
        }
    }

    public func delivered(_ completion: @escaping ([PlatformDeliveredNotification]) -> Void) {
        let items = Self.lock.withLock { hasQuit ? [] : deliveredTickets.compactMap { records[$0] } }
        HostMainQueue.async { completion(items) }
    }

    public func pending(_ completion: @escaping ([PlatformDeliveredNotification]) -> Void) {
        let items = Self.lock.withLock { hasQuit ? [] : pendingTickets.compactMap { records[$0] } }
        HostMainQueue.async { completion(items) }
    }

    public func removeDelivered(identifiers: [String]) {
        guard !identifiers.isEmpty else { return }
        let bytes = Self.encodeIdentifiers(identifiers)
        Self.lock.withLock {
            guard !hasQuit else { return }
            if let hook = removeDeliveredHook { hook(bytes) }
            else if connection != 0 { loom_notifications_remove(loom_notifications_remove_delivered, connection, bytes, bytes.count) }
        }
    }

    public func removePending(identifiers: [String]) {
        guard !identifiers.isEmpty else { return }
        let bytes = Self.encodeIdentifiers(identifiers)
        Self.lock.withLock {
            guard !hasQuit else { return }
            if let hook = removePendingHook { hook(bytes) }
            else if connection != 0 { loom_notifications_remove(loom_notifications_remove_pending, connection, bytes, bytes.count) }
        }
    }

    func shutdown() {
        let active = Self.lock.withLock { () -> Bool in
            guard !hasQuit else { return false }
            hasQuit = true
            return true
        }
        guard active else { return }
        Self.lock.withLock {
            if let hook = removeShownHook { hook() }
            else if connection != 0 { loom_notifications_remove_shown(connection) }
        }
    }

    private func limitToThisRun() {
        guard quitting == nil else { return }
        quitting = NotificationCenter.default.observe([Platform.current.application.notification(.willTerminate)]) { [weak self] in
            self?.shutdown()
        }
    }

    private static func encodeIdentifiers(_ identifiers: [String]) -> [UInt8] {
        var bytes: [UInt8] = []
        for identifier in identifiers {
            bytes.append(contentsOf: identifier.utf8)
            bytes.append(0xFF)
        }
        return bytes
    }

    private static func error(for status: LoomNotificationStatus) -> DesktopNotificationError? {
        switch status {
        case .ok: nil
        case .unavailable: .unavailable
        case .rejected: .rejected
        case .cancelled: .cancelled
        }
    }

    func receive(_ event: LoomNotificationEvent) {
        let text = event.text.map { String(cString: $0) } ?? ""
        var work: (() -> Void)?
        Self.lock.withLock {
            switch event.kind {
            case .connecting:
                state = .connecting
            case .ready:
                state = .ready
                supported = true
                let waiting = waitingAuth
                waitingAuth = []
                if !waiting.isEmpty { work = { waiting.forEach { $0(.authorized) } } }
            case .unavailable:
                state = .unavailable
                supported = false
                let waiting = waitingAuth
                waitingAuth = []
                if !waiting.isEmpty { work = { waiting.forEach { $0(.unsupported) } } }
            case .completed:
                if let completion = completions.removeValue(forKey: event.ticket) {
                    let error = Self.error(for: event.status)
                    work = { completion(error) }
                }
            case .delivered:
                if let notification = records[event.ticket] {
                    work = { [weak self] in self?.delegate?.platformNotificationDelivered(notification) }
                }
            case .opened:
                if let notification = records[event.ticket] {
                    work = { [weak self] in self?.delegate?.platformNotification(notification, didReceive: .opened) }
                }
            case .dismissed:
                if let notification = records[event.ticket] {
                    work = { [weak self] in self?.delegate?.platformNotification(notification, didReceive: .dismissedWithButton) }
                }
            case .replied:
                if let notification = records[event.ticket] {
                    work = { [weak self] in self?.delegate?.platformNotification(notification, didReceive: .replied(text)) }
                }
            case .released:
                records.removeValue(forKey: event.ticket)
            case .sync:
                if let data = event.tickets {
                    pendingTickets = (0..<event.pending_count).map { data[$0] }
                    deliveredTickets = (0..<event.delivered_count).map { data[event.pending_count + $0] }
                } else {
                    pendingTickets = []
                    deliveredTickets = []
                }
            case .lost:
                state = .unavailable
                supported = false
                if Self.centers[connection]?.center === self { Self.centers[connection] = nil }
                let waiting = waitingAuth
                waitingAuth = []
                let pending = completions.sorted { $0.key < $1.key }.map(\.value)
                completions = [:]
                records = [:]
                pendingTickets = []
                deliveredTickets = []
                if !waiting.isEmpty || !pending.isEmpty {
                    work = {
                        waiting.forEach { $0(.unsupported) }
                        pending.forEach { $0(DesktopNotificationError.cancelled) }
                    }
                }
            }
        }
        if let work { HostMainQueue.async(work) }
    }
}

public final class HostPasteboard: PlatformPasteboard {
    private static let shared = HostPasteboard()
    private static let calls = NSLock()
    private static let scheduleLock = NSLock()
    private static var received: Data?
    private static var scheduler: (@escaping () -> Void) -> Void = HostMainQueue.async

    private init() {}

    public static func connect(schedule: ((@escaping () -> Void) -> Void)? = nil) -> HostPasteboard? {
        signal(SIGPIPE, SIG_IGN)
        scheduleLock.withLock { scheduler = schedule ?? HostMainQueue.async }
        return loom_pasteboard_connect({ offer in
            let run = HostPasteboard.scheduleLock.withLock { HostPasteboard.scheduler }
            run { offer() }
        }) ? shared : nil
    }

    public static func png(_ image: PlatformImage) -> Data? {
        guard let pixels = image.pixels?.premultipliedRGBA, let width = UInt32(exactly: image.width), let height = UInt32(exactly: image.height) else { return nil }
        return calls.withLock {
            received = nil
            return loom_pasteboard_encode(width, height, [UInt8](pixels), pixels.count) { HostPasteboard.store($0) } ? received : nil
        }
    }

    public var changeCount: Int { Int(loom_pasteboard_query_bytes(nil, 0, nil).change_count) }
    public var hasString: Bool { loom_pasteboard_query_bytes(nil, 0, nil).has_string }
    public var canReadImage: Bool { loom_pasteboard_query_bytes(nil, 0, nil).can_read_image }
    public var types: [PlatformPasteboardType] { itemContents().types }

    public var filePaths: [String]? {
        let files = itemContents().files
        return files.isEmpty ? nil : files.map(\.path)
    }

    public var pasteboardItems: [PlatformPasteboardItem] {
        let (types, files) = itemContents()
        if !files.isEmpty { return files.map { PlatformPasteboardItem(types: types, fileURL: $0) } }
        return types.isEmpty ? [] : [PlatformPasteboardItem(types: types, fileURL: nil)]
    }

    public func availableType(from types: [PlatformPasteboardType]) -> PlatformPasteboardType? {
        guard !types.isEmpty else { return nil }
        let packed = Self.pack(types.map(\.rawValue))
        let index = Int(loom_pasteboard_query_bytes(packed, packed.count, nil).available)
        return index >= 0 && index < types.count ? types[index] : nil
    }

    public func string(forType type: PlatformPasteboardType) -> String? {
        read(type, text: true).map { String(decoding: $0, as: UTF8.self) }
    }

    public func data(forType type: PlatformPasteboardType) -> Data? { read(type, text: false) }

    public func declareTypes(_ types: [PlatformPasteboardType]) -> Int {
        let packed = Self.pack(types.map(\.rawValue))
        return Int(loom_pasteboard_declare_bytes(packed, packed.count, true))
    }

    public func addTypes(_ types: [PlatformPasteboardType]) -> Int {
        let packed = Self.pack(types.map(\.rawValue))
        return Int(loom_pasteboard_declare_bytes(packed, packed.count, false))
    }

    public func setData(_ data: Data?, forType type: PlatformPasteboardType) -> Bool {
        if let data {
            let bytes = [UInt8](data)
            return loom_pasteboard_set_bytes(type.rawValue, true, bytes, bytes.count)
        }
        return loom_pasteboard_set_bytes(type.rawValue, false, nil, 0)
    }

    public func copyImage(_ image: PlatformImage) -> Bool { write(fileURLs: [], images: [image]) }

    public func write(fileURLs: [URL], images: [PlatformImage]) -> Bool {
        prepareWrite(fileURLs: fileURLs, images: images)()
    }

    public func prepareWrite(fileURLs: [URL], images: [PlatformImage]) -> () -> Bool {
        let files = fileURLs.filter(\.isFileURL)
        let encoded = images.first.flatMap(Self.png)
        guard !files.isEmpty || encoded != nil else { return { false } }
        let packedFiles = Self.pack(files: files)
        let pngBytes = encoded.map { [UInt8]($0) } ?? []
        return { loom_pasteboard_write_bytes(packedFiles, packedFiles.count, pngBytes, pngBytes.count) }
    }

    private func read(_ type: PlatformPasteboardType, text: Bool) -> Data? {
        Self.calls.withLock {
            Self.received = nil
            return loom_pasteboard_read(type.rawValue, text) { HostPasteboard.store($0) } ? Self.received : nil
        }
    }

    private func itemContents() -> (types: [PlatformPasteboardType], files: [URL]) {
        let raw = Self.calls.withLock { () -> Data? in
            Self.received = nil
            _ = loom_pasteboard_query_bytes(nil, 0) { HostPasteboard.store($0) }
            return Self.received
        }
        guard let raw else { return ([], []) }
        return Self.unpackItems([UInt8](raw))
    }

    private static func store(_ bytes: LoomPasteboardBytes) {
        received = bytes.length == 0 ? Data() : Data(bytes: bytes.data, count: bytes.length)
    }

    private static func appendLength(_ count: Int, to out: inout [UInt8]) {
        let n = UInt32(count)
        out.append(contentsOf: [UInt8(n & 255), UInt8((n >> 8) & 255), UInt8((n >> 16) & 255), UInt8(n >> 24)])
    }

    private static func pack(_ strings: [String]) -> [UInt8] {
        strings.reduce(into: []) { out, text in
            let utf8 = Array(text.utf8)
            appendLength(utf8.count, to: &out)
            out.append(contentsOf: utf8)
        }
    }

    private static func pack(files: [URL]) -> [UInt8] {
        files.reduce(into: []) { out, url in
            let utf8 = Array(url.path.utf8)
            out.append(url.hasDirectoryPath ? 1 : 0)
            appendLength(utf8.count, to: &out)
            out.append(contentsOf: utf8)
        }
    }

    private static func unpackItems(_ bytes: [UInt8]) -> ([PlatformPasteboardType], [URL]) {
        var offset = 0
        func readCount() -> Int? {
            guard offset + 4 <= bytes.count else { return nil }
            let n = UInt32(bytes[offset]) | (UInt32(bytes[offset + 1]) << 8) | (UInt32(bytes[offset + 2]) << 16) | (UInt32(bytes[offset + 3]) << 24)
            offset += 4
            return Int(n)
        }
        func readString() -> String? {
            guard let length = readCount(), offset + length <= bytes.count else { return nil }
            let text = String(decoding: bytes[offset..<(offset + length)], as: UTF8.self)
            offset += length
            return text
        }
        guard let typeCount = readCount() else { return ([], []) }
        var types: [PlatformPasteboardType] = []
        types.reserveCapacity(typeCount)
        for _ in 0..<typeCount {
            guard let name = readString() else { return (types, []) }
            types.append(PlatformPasteboardType(name))
        }
        guard let fileCount = readCount() else { return (types, []) }
        var files: [URL] = []
        files.reserveCapacity(fileCount)
        for _ in 0..<fileCount {
            guard offset < bytes.count else { return (types, files) }
            let isDirectory = bytes[offset] != 0
            offset += 1
            guard let path = readString() else { return (types, files) }
            files.append(URL(fileURLWithPath: path, isDirectory: isDirectory))
        }
        return (types, files)
    }
}
