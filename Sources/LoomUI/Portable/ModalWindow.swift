import LoomCore

extension LoomPlatformWindow {
    var modals: ModalWindow {
        if let host = modalHost as? ModalWindow { return host }
        let host = ModalWindow(self)
        modalHost = host
        return host
    }
}

final class ModalWindow {
    typealias Modal = LoomDocumentModal
    private static let rules = LoomRules(document: LoomPlans.modal, trust: .app)
    private weak var window: LoomPlatformWindow?
    private(set) var answer = LoomRecord()
    var id: Value { .int(number(self)) }

    init(_ window: LoomPlatformWindow) { self.window = window }

    deinit {
        if answer["active"] != nil { ask("forget", [id]) }
    }

    func number(_ object: AnyObject?) -> Int {
        object.map { Int(bitPattern: ObjectIdentifier($0)) } ?? 0
    }

    @discardableResult
    func ask(_ name: String, _ arguments: [Value]) -> LoomRecord {
        guard var reader = Self.rules.pageSession?.handle?.tell([.string("modal"), .string(name)] + arguments),
              case let .record(reply) = reader.value() else { return LoomRecord() }
        if case let .record(next) = reply["window"] {
            let previous = answer
            answer = next
            if previous["blur"] != next["blur"] {
                if let old = sheet(previous["blur"]), !old.isClosing { old.rootView.set(["blurShown": .bool(false)]) }
                sheet(next["blur"])?.rootView.set(["blurShown": .bool(true)])
            }
            if (previous["covers"]?.asList ?? []) != next["covers"]?.asList, let parent = window?.contentView {
                let pages = LoomView.liveViews.live + LoomRustSession.owners.compactMap { $0 as? any LoomPageView }
                for view in pages where view.isInside(parent) {
                    view.refreshInlinePlayback()
                }
            }
        }
        return reply
    }

    func sheet(_ value: Value?) -> Modal? {
        value?.asList?[1].asInt.flatMap { Modal.sheets[$0]?() }
    }

    private var redirected: some Sequence<Modal> {
        Modal.live.lazy.filter { [weak window] modal in
            guard let window else { return false }
            return !modal.isClosing && modal.presentingWindow !== window && modal.presents?(window) == true
        }
    }

    func top(placed: Bool) -> Modal? {
        let redirects = redirected.map(\.identity)
        if redirects.isEmpty { return sheet(answer[placed ? "placedTop" : "top"]) }
        return sheet(ask("top", [id, .bool(placed), .list(redirects)])["top"])
    }

    func coversNavigation(inside own: Modal?) -> Bool {
        if let own, answer["navigationException"] == own.identity { return false }
        return answer["covered"] == .bool(true) || redirected.contains { _ in true }
    }

    func covers(_ view: LoomPlatformView) -> Bool {
        answer["covers"]?.asList?.contains {
            guard let root = sheet($0)?.rootView.view, let parent = root.superview else { return false }
            return parent.subviews.prefix { $0 !== root }.contains { view.isInside($0) }
        } == true
    }
}
