import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostNotificationBus: DesktopNotificationBus {
    private static let lock = NSLock()
    private static let sending = NSRecursiveLock()
    private static var connected: HostNotificationBus?

    private let lock = NSLock()
    private let tones = NotificationTones()
    private var names: [UInt32: [String]] = [:]
    private var pendingQuestions: Set<UInt32> = []
    private var isConnected = true
    private let questions = HostReplies<[String]?>()
    private let inhibitions = HostReplies<Bool?>()
    private let replies = HostReplies<UInt32?>()
    private let observers = HostEventObservers<DesktopNotificationSignal>()

    private let askCapabilities: (UInt32) -> Bool
    private let askInhibited: (UInt32) -> Bool
    private let applicationID: (String) -> String
    private let sendNotification: (UInt32, UInt32, DesktopNotificationCall, String?, String) -> Bool
    private let closeNotification: (UInt32) -> Void

    init(
        askCapabilities: @escaping (UInt32) -> Bool = { loom_notifications_capabilities($0) },
        askInhibited: @escaping (UInt32) -> Bool = { loom_notifications_inhibited($0) },
        applicationID: @escaping (String) -> String = HostLauncher.applicationID,
        sendNotification: @escaping (UInt32, UInt32, DesktopNotificationCall, String?, String) -> Bool = HostNotificationBus.send,
        closeNotification: @escaping (UInt32) -> Void = { loom_notifications_close($0) }
    ) {
        self.askCapabilities = askCapabilities
        self.askInhibited = askInhibited
        self.applicationID = applicationID
        self.sendNotification = sendNotification
        self.closeNotification = closeNotification
    }

    static var current: HostNotificationBus? { lock.withLock { connected } }
    var bufferedNameCount: Int { lock.withLock { names.count } }

    private var isCurrent: Bool {
        Self.lock.withLock {
            Self.connected === self && lock.withLock { isConnected }
        }
    }

    public static func connect() -> HostNotificationBus? {
        connect {
            loom_notifications_connect { kind, id, code, text in
                HostNotificationBus.current?.receive(kind, id: id, code: code, text: String(cString: text))
            }
        }
    }

    static func connect(open: () -> Bool) -> HostNotificationBus? {
        connect(open: open, make: { HostNotificationBus() })
    }

    static func connect(open: () -> Bool, make: () -> HostNotificationBus) -> HostNotificationBus? {
        sending.withLock {
            lock.withLock {
                if let connected { return connected }
                let bus = make()
                connected = bus
                guard open() else {
                    connected = nil
                    return nil
                }
                return bus
            }
        }
    }

    public func observe(_ handler: @escaping (DesktopNotificationSignal) -> Void) -> PlatformObservation {
        observers.add(handler)
    }

    private func request<Value>(
        _ pending: HostReplies<Value?>,
        _ reply: @escaping (Value?) -> Void,
        onAdded: ((UInt32) -> Void)? = nil,
        send: (UInt32) -> Bool
    ) {
        let reject: (() -> Void)? = Self.sending.withLock {
            guard let id = begin(pending, reply, onAdded: onAdded) else { return { reply(nil) } }
            if send(id) { return nil }
            return { pending.answer(id, nil) }
        }
        reject?()
    }

    public func capabilities(_ reply: @escaping ([String]?) -> Void) {
        request(questions, reply, onAdded: { self.pendingQuestions.insert($0) }) { id in
            if askCapabilities(id) { return true }
            lock.withLock {
                pendingQuestions.remove(id)
                names.removeValue(forKey: id)
            }
            return false
        }
    }

    public func isInhibited(_ reply: @escaping (Bool?) -> Void) {
        request(inhibitions, reply, send: askInhibited)
    }

    private static func send(_ id: UInt32, replaces: UInt32, call: DesktopNotificationCall, soundFile: String?, applicationID: String) -> Bool {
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
            return loom_notifications_post(id, replaces, call.summary, call.body, applicationID, actions, actions.count, hints, hints.count)
        }
        return post([], [])
    }

    public func notify(_ call: DesktopNotificationCall, replaces: UInt32, reply: @escaping (UInt32?) -> Void) {
        guard isCurrent else { return reply(nil) }
        var soundFile: String?
        if case let .string(path) = call.hints["sound-file"] {
            soundFile = tones.playableFile(path)
        }
        let desktopFile = HostLauncher.desktopFile()
        request(replies, reply) { id in
            let entry = applicationID(desktopFile)
            return isCurrent && sendNotification(id, replaces, call, soundFile, entry)
        }
    }

    public func close(id: UInt32) {
        Self.sending.withLock {
            guard isCurrent else { return }
            closeNotification(id)
        }
    }

    private func begin<Value>(
        _ pending: HostReplies<Value>,
        _ reply: @escaping (Value) -> Void,
        onAdded: ((UInt32) -> Void)?
    ) -> UInt32? {
        Self.lock.withLock {
            guard Self.connected === self else { return nil }
            return lock.withLock {
                guard isConnected else { return nil }
                let id = pending.add(reply)
                onAdded?(id)
                return id
            }
        }
    }

    func receive(_ kind: UInt32, id: UInt32, code: UInt32, text: String) {
        switch kind {
        case 1:
            lock.withLock {
                guard isConnected, pendingQuestions.contains(id) else { return }
                names[id, default: []].append(text)
            }
        case 2:
            let names = lock.withLock {
                pendingQuestions.remove(id)
                return self.names.removeValue(forKey: id) ?? []
            }
            questions.answer(id, code == 1 ? names : nil)
        case 3:
            replies.answer(id, code == 0 ? nil : code)
        case 4:
            observers.notify(.closed(id))
        case 5:
            observers.notify(.invoked(id, action: text))
        case 6:
            observers.notify(.replied(id, text: text))
        case 7:
            observers.notify(.serverChanged)
        case 9:
            inhibitions.answer(id, code == 0 ? nil : code == 2)
        default:
            let (questions, inhibitions, replies) = Self.lock.withLock {
                if Self.connected === self { Self.connected = nil }
                return lock.withLock {
                    isConnected = false
                    pendingQuestions.removeAll()
                    names.removeAll()
                    return (self.questions.removeAll(), self.inhibitions.removeAll(), self.replies.removeAll())
                }
            }
            questions.forEach { $0(nil) }
            inhibitions.forEach { $0(nil) }
            replies.forEach { $0(nil) }
            observers.notify(.serverChanged)
        }
    }
}
