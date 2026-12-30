import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostPortalBus: PortalBus, PortalWorkspaceBus, PortalLocationBus, PortalInhibitBus, PortalCameraBus, PortalAppearanceBus, PortalGlobalShortcutsBus, PortalMemoryBus, PortalNetworkBus, PortalProxyBus, PortalContrastBus, PortalScreenCastBus, @unchecked Sendable {
    private typealias Listeners<Value> = HostEventObservers<(handle: String, value: Value)>

    private static let lock = NSRecursiveLock()
    private static var connected: HostPortalBus?
    private static var current: HostPortalBus? { lock.withLock { connected } }

    private let lock = NSLock()
    private var name = ""
    private let replies = HostReplies<LoomPortalEvent>()
    private let responses = Listeners<PortalFileChooserResponse>()
    private let answers = Listeners<UInt32>()
    private let places = Listeners<PortalLocationUpdate>()
    private let closures = Listeners<Void>()
    private let losses = HostObservers()
    private let observers = HostEventObservers<PortalAppearanceSignal>()
    private let contrastObservers = HostObservers()
    private var hasHighContrast = false
    private let networkObservers = HostObservers()
    private let bindings = Listeners<PortalShortcutResponse>()
    private let signals = HostEventObservers<PortalShortcutSignal>()
    private let warnings = HostEventObservers<UInt8>()
    private var isConnected = false

    init() {}

    public static func connect() -> HostPortalBus? {
        lock.withLock {
            if let connected { return connected.lock.withLock({ connected.isConnected }) ? connected : nil }
            let bus = HostPortalBus()
            connected = bus
            guard loom_portal_connect({ HostPortalBus.current?.receive($0) }) else {
                connected = nil
                return nil
            }
            return bus
        }
    }

    public var uniqueName: String { lock.withLock { name } }
    public var observationCount: Int { responses.count + answers.count + places.count + closures.count + losses.count + bindings.count + signals.count }

    public func onResponse(handle: String, _ handler: @escaping (PortalFileChooserResponse) -> Void) -> PlatformObservation {
        listen(responses, handle, handler)
    }

    public func onResponse(handle: String, _ handler: @escaping (UInt32) -> Void) -> PlatformObservation {
        listen(answers, handle, handler)
    }

    public func onLocation(session: String, _ handler: @escaping (PortalLocationUpdate) -> Void) -> PlatformObservation {
        listen(places, session, handler)
    }

    public func onSessionClosed(session: String, _ handler: @escaping () -> Void) -> PlatformObservation {
        listen(closures, session, handler)
    }

    public func onResponse(handle: String, _ handler: @escaping (PortalShortcutResponse) -> Void) -> PlatformObservation {
        listen(bindings, handle, handler)
    }

    public func onSignal(_ handler: @escaping (PortalShortcutSignal) -> Void) -> PlatformObservation {
        if let observation = lock.withLock({ isConnected ? signals.add(handler) : nil }) { return observation }
        handler(.serviceLost)
        return PlatformBlockObservation {}
    }

    public func onLowMemoryWarning(_ handler: @escaping (UInt8) -> Void) -> PlatformObservation {
        warnings.add(handler)
    }

    public func onServiceLoss(_ handler: @escaping () -> Void) -> PlatformObservation {
        if let observation = lock.withLock({ isConnected ? losses.add(handler) : nil }) { return observation }
        handler()
        return PlatformBlockObservation {}
    }

    public func send(_ request: PortalFileChooserRequest, reply: @escaping (String?) -> Void) {
        let rows = request.options.flatMap { name, option -> [(kind: LoomPortalOptionKind, name: String, text: String, flag: Bool)] in
            switch option {
            case let .string(text): return [(.text, name, text, false)]
            case let .flag(on): return [(.flag, name, "", on)]
            case let .path(bytes): return [(.path, name, String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self), false)]
            case let .filters(filters):
                return filters.flatMap { filter in
                    [(.filter, filter.name, "", false)] + filter.rules.map {
                        switch $0 {
                        case let .glob(pattern): (.glob, "", pattern, false)
                        case let .mimeType(type): (.mimeType, "", type, false)
                        }
                    }
                }
            }
        }
        let id = expect(reply)
        func post(_ options: [LoomPortalOption]) {
            guard options.count < rows.count else {
                return loom_portal_post(id, request.method.rawValue, request.parent, request.title, options, options.count)
            }
            let row = rows[options.count]
            row.name.withCString { name in
                row.text.withCString { post(options + [LoomPortalOption(kind: row.kind, name: name, text: $0, flag: row.flag)]) }
            }
        }
        post([])
    }

    public func createSession(token: String, accuracy: UInt32, reply: @escaping (String?) -> Void) {
        loom_portal_create_session(expect(reply), token, accuracy)
    }

    public func start(session: String, token: String, reply: @escaping (String?) -> Void) {
        loom_portal_start_session(expect(reply), session, token)
    }

    public func inhibitIdle(token: String, reason: String, reply: @escaping (String?) -> Void) {
        loom_portal_inhibit(expect(reply), token, reason)
    }

    public func accessCamera(token: String, reply: @escaping (String?) -> Void) {
        loom_portal_access_camera(expect(reply), token)
    }

    public func makeGlobalShortcuts(sessionEvents: DesktopSessionEvents) -> PortalGlobalShortcuts {
        PortalGlobalShortcuts(bus: self, sessionEvents: sessionEvents, deliver: HostMainQueue.async)
    }

    public func createSession(token: String, sessionToken: String, reply: @escaping (String?) -> Void) {
        loom_portal_create_shortcuts(expect(reply), token, sessionToken)
    }

    public func bind(session: String, shortcut: PortalShortcut, parent: String, token: String, reply: @escaping (String?) -> Void) {
        loom_portal_bind_shortcut(expect(reply), session, shortcut.id, shortcut.description, shortcut.preferredTrigger ?? "", parent, token)
    }

    public func readNetworkStatus(_ reply: @escaping (PortalNetworkStatus?) -> Void) {
        loom_portal_network(replies.add { event in
            reply(event.code == 0 ? PortalNetworkStatus(event.network) : nil)
            HostMainQueue.wake()
        })
    }

    public func availableSourceTypes(reply: @escaping (UInt32?) -> Void) {
        loom_portal_screencast(replies.add { event in
            reply(event.code == 0 ? event.value : nil)
            HostMainQueue.wake()
        })
    }

    public func onNetworkChange(_ handler: @escaping () -> Void) -> PlatformObservation {
        networkObservers.add(handler)
    }

    public func lookUpProxies(for uri: String, _ reply: @escaping @Sendable (PortalProxyReply) -> Void) {
        loom_portal_proxies(replies.add { reply($0.code == 0 ? .proxies($0.texts) : $0.code == 1 ? .missing : .failed) }, uri)
    }

    public func read(_ reply: @escaping (PortalAppearanceSnapshot?) -> Void) {
        loom_portal_appearance(replies.add { reply($0.code == 0 ? PortalAppearanceSnapshot($0.appearance) : nil) })
    }

    public func observe(_ handler: @escaping (PortalAppearanceSignal) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    public func close(handle: String) { loom_portal_close(handle) }
    public func close(request: String) { loom_portal_close(request) }
    public func close(session: String) { loom_portal_close(session) }

    public func openURI(_ uri: String) -> Bool { loom_portal_open_uri(uri) }
    public func openFile(_ path: String) -> Bool { loom_portal_open_file(path, false) }
    public func openDirectory(containing path: String) { _ = loom_portal_open_file(path, true) }
    public func showItems(_ uris: [String]) -> Bool { loom_portal_show_items(uris.joined(separator: "\n")) }

    private func expect(_ reply: @escaping (String?) -> Void) -> UInt32 {
        replies.add { reply($0.text.map { String(cString: $0) }) }
    }

    private func listen<Value>(_ listeners: Listeners<Value>, _ handle: String, _ handler: @escaping (Value) -> Void) -> PlatformObservation {
        listeners.add { if $0.handle == handle { handler($0.value) } }
    }

    var highContrast: Bool { lock.withLock { hasHighContrast } }

    func observeContrast(_ handler: @escaping () -> Void) -> PlatformObservation {
        contrastObservers.add(handler)
    }

    private func receive(_ event: LoomPortalEvent) {
        let text = event.text.map { String(cString: $0) } ?? "", session = event.session.map { String(cString: $0) }
        switch event.kind {
        case .connected:
            lock.withLock { (name, isConnected) = (text, true) }
        case .replied:
            replies.answer(event.id, event)
        case .answered:
            answers.notify((text, event.code))
            bindings.notify((text, PortalShortcutResponse(code: event.code, session: session, shortcuts: event.shortcuts)))
        case .chosen:
            responses.notify((text, PortalFileChooserResponse(code: event.code, uris: event.texts)))
        case .closed:
            closures.notify((text, ()))
            signals.notify(.closed(session: text))
        case .pressed:
            signals.notify(.activated(session: session ?? "", id: text))
        case .released:
            signals.notify(.deactivated(session: session ?? "", id: text))
        case .shortcutsChanged:
            signals.notify(.changed(session: text, shortcuts: event.shortcuts ?? []))
        case .moved:
            places.notify((text, PortalLocationUpdate(event.place)))
        case .lowMemory:
            warnings.notify(UInt8(clamping: event.code))
        case .appearanceChanged:
            observers.notify(.changed)
        case .contrastChanged:
            lock.withLock { hasHighContrast = event.code == 1 }
            contrastObservers.notify()
        case .networkChanged:
            networkObservers.notify()
        case .restarted, .lost:
            if event.kind == .lost { lock.withLock { isConnected = false } }
            losses.notify()
            signals.notify(.serviceLost)
        case .appearanceLost:
            observers.notify(.invalidated)
        }
    }
}

private extension LoomPortalEvent {
    var shortcuts: [PortalBoundShortcut]? {
        items.data == nil ? nil : (0..<items.length).map {
            let item = loom_portal_item(items, $0)
            return PortalBoundShortcut(id: String(cString: item.text), triggerDescription: item.trigger.map { String(cString: $0) })
        }
    }

    var texts: [String] { shortcuts?.map(\.id) ?? [] }
}

private extension PortalAppearanceSnapshot {
    init(_ appearance: LoomPortalAppearance) {
        self.init(colorScheme: Int(appearance.color_scheme),
                  accentColor: appearance.has_accent ? PortalRGB(red: appearance.red, green: appearance.green, blue: appearance.blue) : nil,
                  enableAnimations: !appearance.reduced_motion)
    }
}

private extension PortalNetworkStatus {
    init(_ network: LoomPortalNetwork) {
        self.init(isAvailable: network.available, isMetered: network.metered, connectivity: network.connectivity)
    }
}

private extension PortalLocationUpdate {
    init(_ place: LoomLocation) {
        self.init(latitude: place.latitude, longitude: place.longitude, altitude: place.altitude.measured, accuracy: place.accuracy,
                  speed: place.speed.measured, heading: place.heading.measured,
                  seconds: place.dated ? place.seconds : nil, microseconds: place.dated ? place.microseconds : nil)
    }
}

private extension LoomReading {
    var measured: Double? { known ? value : nil }
}
