import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostNotificationBus: DesktopNotificationBus {
    private static let lock = NSRecursiveLock()
    private static var buses: [UInt32: HostNotificationBus] = [:]

    private let connection: UInt32
    private let tones = NotificationTones()
    private let replies = HostReplies<LoomNotificationEvent>()
    private let observers = HostEventObservers<DesktopNotificationSignal>()

    private init(connection: UInt32) { self.connection = connection }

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

    public func observe(_ handler: @escaping (DesktopNotificationSignal) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    public func capabilities(_ reply: @escaping ([String]?) -> Void) {
        ask({ reply($0.capabilities) }) { loom_notifications_capabilities(connection, $0) }
    }

    public func isInhibited(_ reply: @escaping (Bool?) -> Void) {
        ask({ reply($0.known ? $0.inhibited : nil) }) { loom_notifications_inhibited(connection, $0) }
    }

    public func notify(_ call: DesktopNotificationCall, replaces: UInt32, reply: @escaping (UInt32?) -> Void) {
        var soundFile: String?
        if case let .string(path) = call.hints["sound-file"] {
            soundFile = tones.playableFile(path)
        }
        ask({ reply($0.shown == 0 ? nil : $0.shown) }) { send(call, id: $0, replaces: replaces, soundFile: soundFile) }
    }

    public func close(id: UInt32) { loom_notifications_close(connection, id) }

    private func ask(_ reply: @escaping (LoomNotificationEvent) -> Void, _ send: (UInt32) -> Bool) {
        let id = replies.add(reply)
        if !send(id) { replies.answer(id, LoomNotificationEvent()) }
    }

    private func send(_ call: DesktopNotificationCall, id: UInt32, replaces: UInt32, soundFile: String?) -> Bool {
        let entry = HostLauncher.applicationID()
        var remaining = call.hints.makeIterator()
        func post(_ actions: [LoomNotificationAction], _ hints: [LoomNotificationHint]) -> Bool {
            let index = actions.count * 2
            if index + 1 < call.actions.count {
                return call.actions[index].withCString { key in
                    call.actions[index + 1].withCString { title in
                        post(actions + [LoomNotificationAction(key: key, title: title)], hints)
                    }
                }
            }
            if let (name, hint) = remaining.next() {
                return name.withCString { key in
                    switch hint {
                    case let .flag(on):
                        return post(actions, hints + [LoomNotificationHint(name: key, text: nil, flag: on)])
                    case let .string(value):
                        let text = name == "sound-file" ? soundFile ?? "" : value
                        return text.withCString { post(actions, hints + [LoomNotificationHint(name: key, text: $0, flag: false)]) }
                    }
                }
            }
            return loom_notifications_post(connection, id, replaces, call.summary, call.body, entry, actions, actions.count, hints, hints.count)
        }
        return post([], [])
    }

    private func receive(_ event: LoomNotificationEvent) {
        let text = event.text.map { String(cString: $0) } ?? ""
        switch event.kind {
        case .capabilities, .inhibited, .shown:
            replies.answer(event.id, event)
        case .closed:
            observers.notify(.closed(event.id))
        case .invoked:
            observers.notify(.invoked(event.id, action: text))
        case .replied:
            observers.notify(.replied(event.id, text: text))
        case .lost, .serverChanged:
            if event.kind == .lost { Self.lock.withLock { Self.buses[connection] = nil } }
            observers.notify(.serverChanged)
        }
    }
}

private extension LoomNotificationEvent {
    var capabilities: [String]? {
        names.data.map { data in (0..<names.length).map { String(cString: data[$0].text) } }
    }
}
