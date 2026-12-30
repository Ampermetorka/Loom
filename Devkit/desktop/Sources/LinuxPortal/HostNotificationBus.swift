import CLoomHost
import Foundation
import HostInput
import PlatformLinux
import PlatformServices

public final class HostNotificationBus: DesktopNotificationBus {
    private enum CallOutcome {
        case rejected
        case sent
        case failed(UInt32)
    }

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

    public func capabilities(_ reply: @escaping ([String]?) -> Void) {
        let outcome: CallOutcome = Self.sending.withLock {
            guard let id = begin(questions, reply, onAdded: { self.pendingQuestions.insert($0) }) else { return .rejected }
            if askCapabilities(id) { return .sent }
            lock.withLock {
                pendingQuestions.remove(id)
                names.removeValue(forKey: id)
            }
            return .failed(id)
        }
        switch outcome {
        case .rejected: reply(nil)
        case .sent: break
        case let .failed(id): questions.answer(id, nil)
        }
    }

    public func isInhibited(_ reply: @escaping (Bool?) -> Void) {
        let outcome: CallOutcome = Self.sending.withLock {
            guard let id = begin(inhibitions, reply) else { return .rejected }
            return askInhibited(id) ? .sent : .failed(id)
        }
        switch outcome {
        case .rejected: reply(nil)
        case .sent: break
        case let .failed(id): inhibitions.answer(id, nil)
        }
    }

    private static func send(_ id: UInt32, replaces: UInt32, call: DesktopNotificationCall, soundFile: String?, applicationID: String) -> Bool {
        var text = call.actions.joined()
        let lengths = call.actions.map { $0.utf8.count }
        let hints = call.hints.map { name, hint in
            text += name
            switch hint {
            case let .string(value):
                let string = name == "sound-file" ? soundFile ?? "" : value
                text += string
                return LoomNotificationHint(nameLength: name.utf8.count, textLength: string.utf8.count, isFlag: false, on: false)
            case let .flag(on):
                return LoomNotificationHint(nameLength: name.utf8.count, textLength: 0, isFlag: true, on: on)
            }
        }
        return loom_notifications_post(id, replaces, call.summary, call.body, applicationID, text, lengths, lengths.count, hints, hints.count)
    }

    public func notify(_ call: DesktopNotificationCall, replaces: UInt32, reply: @escaping (UInt32?) -> Void) {
        guard isCurrent else { return reply(nil) }
        var soundFile: String?
        if case let .string(path) = call.hints["sound-file"] {
            soundFile = tones.playableFile(path)
        }
        let desktopFile = HostLauncher.desktopFile()
        let outcome: CallOutcome = Self.sending.withLock {
            guard let id = begin(replies, reply) else { return .rejected }
            let entry = applicationID(desktopFile)
            guard isCurrent else { return .failed(id) }
            return sendNotification(id, replaces, call, soundFile, entry) ? .sent : .failed(id)
        }
        switch outcome {
        case .rejected: reply(nil)
        case .sent: break
        case let .failed(id): replies.answer(id, nil)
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
        onAdded: ((UInt32) -> Void)? = nil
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
