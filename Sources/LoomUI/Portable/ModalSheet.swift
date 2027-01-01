import Foundation
import LoomApp; import LoomCore
import LoomNavigation

protocol ModalSheetContent: AnyObject {
    var policy: [Value] { get }
    var motion: ModalSheet.Motion { get }
    var background: LoomColor? { get }
    var cornerRadius: CGFloat { get }
    var responder: LoomFocusTarget? { get }
    func contains(_ host: LoomFocusHost) -> Bool
    func bind(_ keys: LoomDocumentModal.Bindings?)
    func perform(_ action: String, _ arguments: [Value]) -> KeyHandlerResult?
    func reach(_ step: ModalSheet.Step, _ plan: LoomRecord)
}

final class ModalSheet {
    enum Step { case opens, measures, sizes, placed, updated, closes, gone, appeared(animated: Bool) }
    typealias Motion = (kind: String, from: Value, full: Bool, blurs: Bool, animated: Bool, focus: Bool?)
    private typealias Keys = LoomDocumentModal.Bindings
    private typealias Hooks = LoomDocumentModal
    private typealias Shape = (rect: CGRect, radius: CGFloat, corners: LoomPlatformCorners)
    private typealias Origin = (view: LoomPlatformView, shape: Shape, region: LoomDocumentModal.Region?)

    static var sheets: [Int: () -> ModalSheet?] = [:]
    static var live: some Sequence<ModalSheet> { sheets.values.lazy.compactMap { $0() } }
    private static var count = 0

    let owner: Int, identity: Value
    let window: LoomPlatformWindow, parentView: LoomPlatformView?
    let opening: LoomRecord
    private(set) var frame: ModalFrame!
    private(set) weak var content: ModalSheetContent?
    var source: (() -> LoomPlatformView?)?
    var region: (() -> LoomDocumentModal.Region?)?
    var snapshot: (image: LoomPixelImage, screenRect: CGRect)?
    var presents: ((LoomPlatformWindow) -> Bool)?
    private(set) var isClosing = false
    private(set) var morph: LoomDocumentModalMorphing?
    private(set) var monitor: LoomEventMonitor?
    private var host: ModalWindow { window.modals }
    private var parent: LoomPlatformView? { parentView ?? window.contentView }
    private var previous: (focus: LoomFocusReturn, owner: () -> AnyObject?)?
    private var guardsReturn = false
    private weak var held: LoomPlatformView?
    private var sourceHold: (id: Int, restore: () -> Void)?
    private var regionHold: ((Bool) -> Void)?
    private var regionLands = false
    private var start: (shape: Shape?, image: LoomPixelImage?)
    private var layerMotion: Double?
    private var reported: [Value] = []
    private var wasShown = false, isWaiting = false
    private var stopWaiting: (() -> Void)?

    init(over window: LoomPlatformWindow, covering parent: LoomPlatformView?, _ command: String, _ facts: [Value]) {
        (self.window, parentView) = (window, parent)
        Self.count += 1
        owner = Self.count
        identity = .list([window.modals.id, .int(owner), .int(1)])
        opening = window.modals.ask(command, [identity, .int(window.modals.number(parent))] + facts)
    }

    deinit {
        stopWaiting?()
        guard frame != nil, Self.sheets[owner] != nil else { return }
        gone()
        if !isClosing { NotificationCenter.default.post(name: Hooks.stackDidChange, object: window) }
    }

    func attach(_ frame: ModalFrame, _ content: ModalSheetContent) {
        (self.frame, self.content) = (frame, content)
        Self.sheets[owner] = { [weak self] in self }
        frame.onUpdate = { [weak self] in
            self?.report()
            self?.content?.reach(.updated, [:])
        }
    }

    func bind() {
        func handler(_ event: String, orElse missing: KeyHandlerResult) -> (() -> KeyHandlerResult)? {
            guard opening[event] == .bool(true) else { return nil }
            return { [weak self] in self?.route(event) ?? missing }
        }
        var keys = Keys(escape: handler("escape", orElse: .invokeNext), enter: handler("enter", orElse: .invokeNext), pointer: handler("pointer", orElse: .rejected))
        if opening["responder"] == .bool(true) { keys.responder = { [weak content] in content?.responder as? LoomPlatformResponder } }
        if case let .record(input) = opening["anyKey"] { keys.any = { [weak self] in self?.perform(input, []) ?? .rejected } }
        content?.bind(keys)
        NotificationCenter.default.post(name: Hooks.stackDidChange, object: window)
    }

    func listen(_ keys: LoomDocumentModal.Bindings) {
        monitor = LoomPlatformView.input.monitor([.keyDown, .primaryDown, .secondaryDown]) { [weak self] event in
            guard let self, event.eventWindow === window else { return false }
            let answer = host.answer, id = identity
            if event.eventKind != .keyDown {
                if answer["finish"]?.asList?.contains(id) == true { keys.closingPress?() }
                return answer["keys"] == id && keys.pointer?() == .invoked
            }
            guard !window.isComposing else { return false }
            switch LoomKeyNames.navigation(event.keyCode) {
            case "escape": return answer["escape"] == id && keys.escape?() == .invoked
            case "return": return (answer["enter"] == id || answer["guard"] == id) && keys.enter?() == .invoked
            default: return answer["keys"] == id && keys.any?() == .invoked
            }
        }
    }

    func route(_ event: String, _ arguments: [Value] = []) -> KeyHandlerResult {
        guard let content else { return .invokeNext }
        return perform(host.ask("route", [identity, .string(event)] + content.policy), arguments)
    }

    private func perform(_ input: LoomRecord, _ arguments: [Value]) -> KeyHandlerResult {
        guard let content, let action = input["action"]?.asString else { return .invokeNext }
        let result = action == "ignore" ? nil : content.perform(action, arguments)
        if input["handBack"] == .bool(true), isClosing, guardsReturn { handBackKeyboard() }
        return result ?? (input["consume"] == .bool(true) ? .invoked : .rejected)
    }

    private static func keyboard(_ host: LoomFocusHost?) -> AnyObject? { (host as? LoomView)?.documentTextInput ?? host }

    func contains(_ host: LoomFocusHost) -> Bool {
        frame.root.map { host.isInside($0) } == true || content?.contains(host) == true
    }

    private func reportFocus(saving: Bool = false) {
        let focus = window.currentFocus, owner = Self.keyboard(focus.host)
        if saving { previous = (focus, { [weak owner] in owner }) }
        let inside = focus.host.flatMap { focused in
            Self.live.filter { $0.window === window && $0.contains(focused) }.max { $0.owner < $1.owner }
        }
        let target = focus.host.map { Value.list([host.id, .int(host.number($0)), .int(host.number(owner))]) } ?? host.id
        host.ask("focus", [target, inside?.identity ?? .null])
    }

    func handBackKeyboard() {
        guard isClosing, content != nil else { return }
        reportFocus()
        let answer = host.ask("handBack", [identity, .bool(window.isKeyWindow)])
        bindClosing { .invoked }
        apply(answer)
    }

    private func bindClosing(enter: (() -> KeyHandlerResult)? = nil) {
        content?.bind(nil)
        guard enter != nil || opening["preview"] != .bool(true) else { return }
        content?.bind(Keys(enter: enter, closingPress: { [weak self] in self?.finishClosing() }))
    }

    private func detach() {
        guard let content, Self.sheets[owner] != nil else { return }
        content.bind(nil)
        content.reach(.gone, [:])
        gone()
        (self.content, presents) = (nil, nil)
    }

    func report(appeared: Bool = false) {
        guard !isClosing else { return }
        let inset = Hooks.host.inset(window)
        let visible = appeared || reported.last == .bool(true)
        let covers = visible && parent.map { frame.hides($0.bounds.insetBy(dx: inset, dy: inset)) } == true
        let chrome: [Value] = [identity, .bool(frame.value("full")?.isTruthy == true), .bool(frame.value("blur")?.isTruthy == true),
                               .double(frame.value("dimAlpha")?.asDouble ?? 0), .bool(covers), .bool(frame.root?.isHidden == true), .bool(visible)]
        guard chrome != reported else { return }
        reported = chrome
        host.ask("chrome", chrome)
    }

    func show(when wait: (@escaping () -> Void) -> () -> Void) {
        guard content != nil, !wasShown, !isClosing else { return }
        (wasShown, isWaiting) = (true, true)
        let stop = wait { [weak self] in
            guard let self, isWaiting, !isClosing, content != nil else { return }
            isWaiting = false
            if opening["preview"] != .bool(true) { Hooks.host.arrowCursor() }
            present()
        }
        if isClosing { stop() } else { stopWaiting = stop }
    }

    func dismiss(common: Bool = true, delay: CGFloat? = nil, before: (() -> Void)? = nil) {
        guard !isClosing else { return }
        isClosing = true
        reportFocus()
        stopWaiting?()
        stopWaiting = nil
        bindClosing()
        content?.reach(.closes, [:])
        let frame = frame!
        let plan = host.ask("close", [identity, .bool(window.isKeyWindow), .bool(common), .bool(LoomModalMorph.reduceMotion())])
        handOverDim(plan, closing: true, animated: delay == nil)
        apply(plan)
        guardsReturn = plan["guardReturn"] == .bool(true)
        NotificationCenter.default.post(name: Hooks.stackDidChange, object: window)
        before?()
        if plan["stored"] == .bool(true), let landing = landing(plan) {
            if landing.live == nil { frame.play("dismiss", [.string("morph"), .null]) }
            startMorph(landing.shape, image: landing.image, liveControl: landing.live) { [weak self, frame] in
                guard let self else { frame.root?.removeFromSuperview(); return }
                guard landing.live == nil else { return finishClosing() }
                let chrome = frame.windowMotion.filter { $0.carrier == "chrome" }
                frame.play("dismiss", [.string("morphEnd"), .null], moving: chrome, holdsLastFrame: true) { [frame] in frame.root?.removeFromSuperview() }
                detach()
            }
            return
        }
        if regionLands {
            morph?.cancel()
            morph = nil
        }
        let leave = { [weak self, frame] in
            frame.root?.removeFromSuperview()
            self?.detach()
        }
        if let delay {
            DispatchQueue.main.asyncAfter(deadline: .now() + Double(delay), execute: leave)
        } else {
            frame.play("dismiss", [.string("common"), layerMotion.map(Value.double) ?? .null], moving: frame.windowMotion, holdsLastFrame: true, completion: leave)
        }
    }

    private func finishClosing() {
        morph?.cancel()
        morph = nil
        frame.root?.removeFromSuperview()
        detach()
    }

    private func gone() {
        if isClosing { reportFocus() }
        let answer = host.ask("gone", [identity, .bool(window.isKeyWindow)])
        apply(answer)
        Self.sheets[owner] = nil
        if !isClosing { handOverDim(answer, closing: true, animated: false) }
    }

    private func apply(_ answer: LoomRecord) {
        if answer["release"]?.asInt != nil {
            sourceHold?.restore()
            sourceHold = nil
        }
        if answer["restore"]?.asList != nil, let previous, let owner = previous.owner(), let target = previous.focus.target(in: window, allowing: {
            Self.keyboard($0) === owner && host.sheet(host.answer["top"])?.contains($0) != false
        }) { _ = window.focus(target) }
        if case let .bool(hold) = answer["regionHold"] {
            regionHold?(hold)
            if !hold { regionHold = nil }
        }
    }

    private func handOverDim(_ answer: LoomRecord, closing: Bool, animated: Bool) {
        guard let frame = host.sheet(answer["dimmed"])?.frame else { return }
        frame.play("handOver", [.bool(closing), frame.value("dimAlpha") ?? .null, Hooks.dimDuration(closing: closing, animated: animated)])
    }

    private func origin(_ plan: LoomRecord) -> Origin? {
        if plan["source"] == .bool(true), let view = source?(), Hooks.offersMorph(view, view.bounds, in: window, held: view === held) {
            let shape = Hooks.host.controlShape(view)
            return (view, (view.bounds, shape.radius, shape.corners), nil)
        }
        guard plan["region"] == .bool(true), let region = region?(), Hooks.offersMorph(region.view, region.rect, in: window) else { return nil }
        return (region.view, (region.rect, region.cornerRadius, LoomModalMorph.allCorners), region)
    }

    private func place(_ origin: Origin, _ rect: CGRect? = nil) -> Shape {
        (frame.page.convert(rect ?? origin.shape.rect, from: origin.view), origin.shape.radius, origin.shape.corners)
    }

    private func landing(_ plan: LoomRecord) -> (shape: Shape, image: LoomPixelImage?, live: (layer: LoomPlatformLayer, host: LoomPlatformView)?)? {
        let origin = origin(plan), live = origin?.region?.landingLayer, size = frame.box.frame.size
        let asks = live != nil && Hooks.planner.evaluate("modalLive", [.bool(regionLands), .double(size.width), .double(size.height)])["ask"] == .bool(true)
        let layer = asks ? live?() : nil
        let answer = host.ask("landing", [identity, .list([origin != nil, live != nil, layer != nil, start.shape != nil, start.image != nil].map(Value.bool))])
        apply(answer)
        let target = answer["landing"]?.asString
        if target == "picture" { return start.shape.map { ($0, start.image, nil) } }
        guard let origin, target == "live" || target == "shape" else { return nil }
        return target == "live" ? (place(origin), nil, layer.map { ($0, origin.view) }) : (place(origin), start.image, nil)
    }

    private func startMorph(_ shape: Shape, image: LoomPixelImage?, liveControl: (layer: LoomPlatformLayer, host: LoomPlatformView)? = nil, onClose: (() -> Void)? = nil) {
        let opening = onClose == nil
        guard let content, let frame else { return }
        let style = frame.page.visualStyle(ofElement: "modal.container").flatMap { $0.borderWidth > 0 ? $0 : nil }
        let border = style?.borderColor.map { frame.page.theme.color($0, default: "clear") }.flatMap { $0.alpha > 0 ? $0 : nil }
        let previous = opening ? nil : morph
        previous?.cancel()
        frame.isMorphing = true
        frame.set(["morphing": .bool(true)])
        let restore = { [weak frame] (view: LoomPlatformView) in
            guard let frame else { return }
            frame.isMorphing = false
            frame.reattach(view)
            frame.set(["morphing": .bool(false)])
        }
        morph = Hooks.host.morph(.init(opening: opening, host: frame.page, liveContent: frame.box, restore: restore,
            image: image, background: content.background, borderWidth: border == nil ? 0 : style?.borderWidth ?? 0, borderColor: border,
            cornerRadius: content.cornerRadius, controlCornerRadius: shape.radius, controlCorners: shape.corners,
            control: shape.rect, modal: frame.boxFrame, liveControl: liveControl, startingFrame: previous?.presentedOpeningFrame, completion: { [weak self] in
                self?.morph = nil
                onClose?()
            }))
        if morph == nil {
            if opening { restore(frame.box) } else { frame.isMorphing = false }
        }
    }

    private func present() {
        guard let parent, let content, let frame, let root = frame.root else { return }
        let motion = content.motion
        let plan = host.ask("present", [identity, .string(motion.kind), .bool(LoomModalMorph.reduceMotion()), Hooks.layerDuration.map(Value.double) ?? .null])
        guard !plan.isEmpty else { return }
        let origin = origin(plan), button = origin?.region == nil ? origin?.view : nil
        let shared = button.flatMap { button in Self.live.first { $0.held === button }?.sourceHold }
        let floating = parent.subviews.filter(Hooks.host.floatsAbove).map { Value.int(host.number($0)) }
        report()
        reportFocus(saving: true)
        let answer = host.ask("ready", [identity, button.map { _ in .int(shared?.id ?? owner) } ?? .null, motion.focus.map(Value.bool) ?? .null, .list(floating),
                                        Hooks.rectValue(parent.bounds), .double(Hooks.host.inset(window))])
        guard !answer.isEmpty else { return }
        content.reach(.opens, plan)
        root.frame = answer.frame("rect")
        frame.outline = answer.dimension("corner")
        content.reach(.measures, plan)
        if frame.page.hasPendingUpdate {
            ModalFrame.joinRunLoopCommit()
            frame.page.updateNow()
        }
        frame.box.frame = frame.boxFrame
        content.reach(.sizes, plan)
        layerMotion = plan["layer"]?.asDouble
        let above = answer["insertBefore"]?.asInt.flatMap { id in Self.sheets[id]?()?.frame.root ?? parent.subviews.first { host.number($0) == id } }
        let reveal = Hooks.host.prepare([root]) {
            parent.addSubview(root, positioned: above == nil ? .above : .below, relativeTo: above)
            handOverDim(answer, closing: false, animated: motion.animated)
        }
        let grows = answer["motion"]?.asString
        if let origin, grows == "grow" || grows == "region" {
            start.image = button.map { LoomModalMorph.controlImage($0) } ?? LoomModalMorph.controlImage(origin.view, rect: origin.shape.rect)
            start.shape = origin.region?.landingLayer == nil ? place(origin) : nil
            startMorph(place(origin, button.map { LoomModalMorph.displayedBounds($0) }), image: start.image)
        } else if grows == "snapshot", let snapshot = snapshot ?? LoomModalMorphContext.consumeSnapshot().map({ ($0.image, $0.screenRect) }) {
            startMorph((frame.page.convert(window.rect(fromScreen: snapshot.screenRect), from: nil), 0, LoomModalMorph.allCorners), image: snapshot.image)
        }
        content.reach(.placed, plan)
        regionHold = grows == "region" ? origin?.region?.onHold : nil
        let started = host.ask("started", [identity, .bool(morph != nil), .bool(regionHold != nil)])
        regionLands = origin?.region?.landingLayer != nil && started["regionHold"] == .bool(true)
        if morph != nil, grows == "grow", let button {
            (held, sourceHold) = (button, shared)
            if let id = started["hide"]?.asInt { sourceHold = (id, Hooks.hideSource(button)) }
        }
        apply(started)
        if case let .bool(takes) = answer["takeFocus"] { window.makeFirstResponder(takes ? content.responder as? LoomPlatformResponder : nil) }
        if !motion.animated { content.reach(.appeared(animated: false), plan) }
        reveal()
        guard motion.animated else { return report(appeared: true) }
        let enter = Hooks.styled("enterSheet", [.string(motion.kind), .bool(motion.full), .bool(morph == nil && plan["ordinary"] == .bool(true)),
            .bool(motion.blurs), motion.from, Hooks.rectValue(frame.box.frame)])
        frame.play("present", [enter["body"] ?? .null, layerMotion.map(Value.double) ?? .null], moving: frame.windowMotion) { [weak self] in
            guard let self, !isClosing else { return }
            self.content?.reach(.appeared(animated: true), plan)
            report(appeared: true)
        }
    }
}
