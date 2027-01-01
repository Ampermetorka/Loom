import CLoomBridge
import LoomBridge
import Foundation
import LoomCore

public final class LoomMockSession {
    @_spi(LoomDesktop) public var delivery: ((Double, @escaping () -> Void) -> () -> Void)?
    @_spi(LoomDesktop) public var missing: ((String) -> Void)?

    @_spi(LoomDesktop) public typealias Call = (name: String, arguments: [Value], answer: Value?, kind: String)

    private final class Subscription {
        var cancelled = false
        var cancel: [() -> Void] = []
    }

    private typealias Delivery = (due: Double, token: UInt64, interval: Double?, work: () -> Void)

    private(set) var calls: [Call] = []
    private(set) var errors: [String] = []
    private var cursors: [String: Int] = [:], queue: [Delivery] = [], nextToken: UInt64 = 0
    private(set) var time: Double = 0
    private let recordCalls: Bool

    public init(recordCalls: Bool = true) { self.recordCalls = recordCalls }

    @_spi(LoomDesktop) public func libraries(_ registry: LoomLibraries, document: Document, responses: [String: Value]) -> LoomLibraries {
        let libraries = LoomLibraries().merged(with: registry)
        let scripts: [String: Script]
        do { scripts = try Script.bind(responses, live: false) } catch {
            errors.append(String(describing: error))
            return libraries
        }
        for name in document.functions {
            let scripted = scripts[name]
            let missing = registry.isUnimplemented(name)
            for kind in registry.functions(named: name).map(\.kind) {
                switch kind {
                case .pure where scripted != nil || missing:
                    libraries.implement(name) { [weak self] arguments in
                        self?.response(name, kind, arguments, scripted)?.value ?? .null
                    }
                case .pure where recordCalls:
                    libraries.implement(name) { [weak self] arguments in
                        let result = registry.callPure(name, arguments)
                        self?.record(name, kind, arguments, answer: result)
                        return result
                    }
                case .action where scripted != nil || missing:
                    libraries.implementAction(name) { [weak self] arguments, call in
                        guard let self, let response = self.response(name, kind, arguments, scripted) else { return }
                        response.messages(arguments, issue: { self.errors.append("\(name): \($0)") }) { delay, event, payload in
                            self.schedule(delay) { call.send(event, payload.asList ?? []) }
                        }
                    }
                case .action where recordCalls:
                    libraries.implementAction(name) { [weak self] arguments, call in
                        self?.record(name, kind, arguments)
                        registry.callAction(name, arguments, call)
                    }
                case .source where scripted != nil || missing || (delivery == nil && (name.hasPrefix("time.") || name == "motion.reduced")):
                    libraries.implementSource(name) { [weak self] arguments, _, emit in
                        let subscription = Subscription()
                        guard let self, let response = self.response(name, kind, arguments, scripted) else { return {} }
                        if let value = response.value { emit(value) }
                        response.messages(nil, issue: { self.errors.append("\(name): \($0)") }) { delay, _, value in
                            subscription.cancel.append(self.schedule(delay) { [weak subscription] in if subscription?.cancelled == false { emit(value) } })
                        }
                        return { subscription.cancelled = true; subscription.cancel.forEach { $0() } }
                    }
                case .async where delivery == nil && scripted == nil && name == "time.sleep":
                    libraries.implementAsync(name) { [weak self] arguments, call in
                        guard let self else { return }
                        self.record(name, kind, arguments)
                        call.onCancel { [weak self] in self?.record("await.cancel", kind, [.string(name)] + arguments) }
                        let raw = arguments.first?.asDouble ?? 0, milliseconds = raw.isFinite && raw > 0 ? min(raw, 3_600_000) : 0
                        guard milliseconds > 0 else { return call.reply(.bool(true)) }
                        self.schedule(milliseconds) { call.reply(.bool(true)) }
                    }
                case .async where scripted != nil || missing:
                    libraries.implementAsync(name) { [weak self] arguments, call in
                        guard let self else { return }
                        let response = self.response(name, kind, arguments, scripted)
                        call.onCancel { [weak self] in self?.record("await.cancel", kind, [.string(name)] + arguments) }
                        if let response, response.delay == nil { self.errors.append("\(name): delayMs is out of range") }
                        self.schedule(response?.delay ?? 0) {
                            if let failure = response?.failure { call.fail(failure) } else { call.reply(response?.value ?? .null) }
                        }
                    }
                default:
                    break
                }
            }
        }
        return libraries
    }

    struct Response: Decodable {
        struct Message: Decodable {
            let index: Int
            let issue, handler: String?
            let badDelay: Bool?
            let delay: Double?
        }
        let whole: Bool
        let delay: Double?
        let replies, publish: [Message]
        var raw: Value = .null
        enum CodingKeys: CodingKey { case whole, delay, replies, publish }

        var value: Value? { whole ? raw : raw[mock: "value"] }
        var failure: Value? { raw[mock: "error"] }

        func messages(_ arguments: [Value]?, issue: ((String) -> Void)? = nil, send: (Double, String, Value) -> Void) {
            let source = arguments == nil
            let items = raw[mock: source ? "publish" : "replies"]?.asList ?? []
            for item in source ? publish : replies {
                if let problem = item.issue {
                    if item.badDelay == true { issue?("delayMs is out of range") }
                    issue?(problem)
                    continue
                }
                guard item.index < items.count else { continue }
                let fields = item.index < 0 ? raw[mock: "reply"] : items[item.index]
                send(item.delay ?? 0, item.handler ?? arguments?.first?.text ?? "", fields?[mock: source ? "value" : "args"] ?? .null)
            }
        }
    }

    struct Script: Decodable {
        var single: Response?
        var sequence: [Response]?
        var table: [String: Response]?
        var raw: Value = .null
        enum CodingKeys: CodingKey { case single, sequence, table }

        static func bind(_ values: [String: Value], live: Bool) throws -> [String: Script] {
            guard !values.isEmpty else { return [:] }
            let input = LoomRustPacket(.list([.bool(live), .record(values)])).bytes
            let bytes = try loom_mock_bind(0, input, input.count).bytes()
            var scripts = try JSONDecoder().decode([String: Script].self, from: Data(bytes))
            guard scripts.count == values.count else { throw LoomBridgeError.failed }
            for (key, raw) in values { scripts[key]?.raw = raw }
            return scripts
        }

        func reply(key: String, cursors: inout [String: Int], repeatLast: Bool, advance: Bool = true, arguments: [Value] = []) -> Response? {
            var reply = single
            if let sequence {
                let cursor = advance ? cursors[key, default: 0] : 0
                let index = cursor < sequence.count ? cursor : (repeatLast ? sequence.count - 1 : -1)
                if advance, cursor < sequence.count { cursors[key] = cursor + 1 }
                guard index >= 0, let values = raw[mock: "sequence"]?.asList, index < values.count else { return nil }
                reply = sequence[index]
                reply?.raw = values[index]
            } else if let table {
                let argument = arguments.first?.text ?? ""
                reply = table[argument]
                reply?.raw = raw[mock: "byArgument"]?[mock: argument] ?? .null
            } else {
                reply?.raw = raw
            }
            return reply
        }
    }

    private func record(_ name: String, _ kind: LoomFunction.Kind, _ arguments: [Value], answer: Value? = nil) {
        if recordCalls { calls.append((name, arguments, answer, kind.name)) }
    }

    private func response(_ name: String, _ kind: LoomFunction.Kind, _ arguments: [Value], _ script: Script?) -> Response? {
        let response = script?.reply(key: name, cursors: &cursors, repeatLast: delivery != nil, arguments: arguments)
        if script == nil { missing?(name) }
        if response == nil, let replies = script?.sequence, delivery == nil {
            errors.append("\(name): mock responses exhausted at call \(replies.count + 1)")
        }
        record(name, kind, arguments, answer: response?.raw ?? (script?.sequence == nil ? nil : script?.raw))
        return response
    }

    @discardableResult
    private func schedule(_ delay: Double, _ work: @escaping () -> Void) -> () -> Void {
        if let delivery { return delivery(delay, work) }
        push(due: time + delay, work: work)
        return {}
    }

    func scheduleTimer(_ kind: LoomTimerKind, seconds: Double, fire: @escaping () -> Void) -> (() -> Void)? {
        let delay = (seconds * 1e9).rounded() / 1e6
        let token = push(due: time + delay, interval: kind == .every ? delay : nil, work: fire)
        return { [weak self] in self?.queue.removeAll { $0.token == token } }
    }

    @discardableResult
    private func push(due raw: Double, token: UInt64? = nil, interval: Double? = nil, work: @escaping () -> Void) -> UInt64 {
        let due = raw > 0 ? raw : 0
        let id = token ?? { nextToken += 1; return nextToken }()
        var low = 0, high = queue.count
        while low < high {
            let mid = (low + high) / 2
            if queue[mid].due > due { low = mid + 1 } else { high = mid }
        }
        queue.insert((due, id, interval, work), at: low)
        return id
    }

    func advance(_ milliseconds: Double, settle: () -> Void) throws {
        let end = time + milliseconds
        guard (0...3_600_000).contains(milliseconds), end.isFinite else { throw LoomToolError("advance requires milliseconds between 0 and 3600000") }
        var delivered = 0
        while let next = queue.last, next.due <= end {
            guard delivered < 10_000 else { throw LoomToolError("mock delivery limit exceeded: more than 10000 replies and timer firings in one advance; advance in smaller steps or slow the every(…) timer") }
            queue.removeLast()
            if let interval = next.interval { push(due: next.due + interval, token: next.token, interval: interval, work: next.work) }
            time = next.due; delivered += 1; next.work(); settle()
        }
        time = end
    }
}

private extension Value {
    subscript(mock key: String) -> Value? {
        guard case let .record(record) = self else { return nil }
        return record[key]
    }
}
