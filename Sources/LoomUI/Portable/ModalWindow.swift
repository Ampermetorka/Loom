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
                if let old = sheet(previous["blur"]), !old.isClosing { old.frame.set(["blurShown": .bool(false)]) }
                sheet(next["blur"])?.frame.set(["blurShown": .bool(true)])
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

    func sheet(_ value: Value?) -> ModalSheet? {
        value?.asList?[1].asInt.flatMap { ModalSheet.sheets[$0]?() }
    }

    private var redirected: some Sequence<ModalSheet> {
        ModalSheet.live.lazy.filter { [weak window] modal in
            guard let window else { return false }
            return !modal.isClosing && modal.window !== window && modal.presents?(window) == true
        }
    }

    func top(placed: Bool) -> ModalSheet? {
        let redirects = redirected.map(\.identity)
        if redirects.isEmpty { return sheet(answer[placed ? "placedTop" : "top"]) }
        return sheet(ask("top", [id, .bool(placed), .list(redirects)])["top"])
    }

    func coversNavigation(inside own: LoomDocumentModal?) -> Bool {
        if let own, answer["navigationException"] == own.sheet.identity { return false }
        return answer["covered"] == .bool(true) || redirected.contains { _ in true }
    }

    func covers(_ view: LoomPlatformView) -> Bool {
        answer["covers"]?.asList?.contains {
            guard let root = sheet($0)?.frame.root, let parent = root.superview else { return false }
            return parent.subviews.prefix { $0 !== root }.contains { view.isInside($0) }
        } == true
    }

    func accessible(in root: LoomPlatformView) -> [LoomPlatformView]? {
        guard window?.contentView === root else { return nil }
        let siblings = root.subviews
        for id in (answer["active"]?.asList ?? []).reversed() {
            guard let modal = sheet(id), modal.opening["blocks"] == .bool(true), modal.parentView == nil,
                  let view = modal.frame.root, !view.isHidden, let index = siblings.firstIndex(of: view) else { continue }
            var visible = Array(siblings[index...])
            if let content = (modal.content as? LoomDocumentModal)?.content?.view, siblings[..<index].contains(content) { visible.insert(content, at: 0) }
            return visible
        }
        return nil
    }
}
