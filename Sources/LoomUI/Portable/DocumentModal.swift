import Foundation
import LoomApp; import LoomCore
import LoomNavigation

extension LoomHostWindow {
    fileprivate var currentFocus: LoomFocusReturn { LoomFocusReturn(focusTarget, host: focusedHost) }
    public func focusRestorer() -> () -> Bool {
        let saved = currentFocus
        return { [weak self] in
            guard let self, let target = saved.target(in: self, allowing: { _ in true }) else { return false }
            return self.focus(target)
        }
    }
}

public protocol LoomMorphCornerProviding: AnyObject {
    var morphCornerRadius: CGFloat { get }
    var morphCorners: LoomPlatformCorners { get }
}

public protocol LoomDocumentModalContent: AnyObject {
    var view: LoomPlatformView { get }
    var modalFrame: CGRect { get set }
    var modalSize: CGSize { get }
    var modalTraits: LoomDocumentModal.Traits { get }
    var modalCornerRadius: CGFloat { get }
    var modalBackgroundColor: LoomColor? { get }
    func modalChrome(bounds: CGSize) -> LoomDocumentModal.Chrome
    func modalAttach(_ modal: LoomDocumentModal?, window: LoomHostWindow)
    func modalLoad()
    func modalWhenReady(_ ready: @escaping () -> Void) -> () -> Void
    func modalWillAppear()
    func modalDidAppear(_ animated: Bool)
    func modalWillDisappear()
    func modalDidDisappear()
    func modalMeasure(_ size: CGSize)
    func modalLayout(_ frame: CGRect, duration: Double?, curve: String)
    func modalDidResize(_ size: CGSize, animated: Bool)
    func modalPerform(_ action: String, _ arguments: [Value], in modal: LoomDocumentModal) -> LoomDocumentModal.KeyResult?
    func modalFirstResponder() -> LoomFocusTarget?
}

public extension LoomDocumentModalContent {
    func modalAttach(_ modal: LoomDocumentModal?, window: LoomHostWindow) {}
    func modalLoad() {}
    func modalWhenReady(_ ready: @escaping () -> Void) -> () -> Void { ready(); return {} }
    func modalWillAppear() {}
    func modalDidAppear(_ animated: Bool) {}
    func modalWillDisappear() {}
    func modalDidDisappear() {}
    func modalMeasure(_ size: CGSize) {}
    func modalDidResize(_ size: CGSize, animated: Bool) {}
}

extension LoomDocumentModal {
    public struct Chrome {
        public var document: Document
        public var state: [String: Value]
        public var context: LoomUIContext
        public var images: [String: LoomPixelImage]
        public var footerView: LoomPlatformView?

        public init(document: Document, state: [String: Value], context: LoomUIContext, images: [String: LoomPixelImage] = [:], footerView: LoomPlatformView? = nil) {
            self.document = document
            self.state = state
            self.context = context
            self.images = images
            self.footerView = footerView
        }
    }

    public struct Bindings {
        public var responder: (() -> LoomPlatformResponder?)?
        public var any: (() -> KeyResult)?
        public var escape: (() -> KeyResult)?
        public var enter: (() -> KeyResult)?
        public var pointer: (() -> KeyResult)?
        public var closingPress: (() -> Void)?
    }

    public struct Region {
        public let view: LoomPlatformView
        public let rect: CGRect
        public let cornerRadius: CGFloat
        public let onHold: ((Bool) -> Void)?
        public let landingLayer: (() -> LoomPlatformLayer?)?

        public init(view: LoomPlatformView, rect: CGRect, cornerRadius: CGFloat = 0, onHold: ((Bool) -> Void)? = nil, landingLayer: (() -> LoomPlatformLayer?)? = nil) {
            self.view = view
            self.rect = rect
            self.cornerRadius = cornerRadius
            self.onHold = onHold
            self.landingLayer = landingLayer
        }

        public init(host: LoomHost, rect: CGRect, cornerRadius: CGFloat = 0, onHold: ((Bool) -> Void)? = nil, landing: (() -> LoomHostLayer?)? = nil) {
            self.init(view: host.appKitView ?? LoomPlatformView(), rect: rect, cornerRadius: cornerRadius, onHold: onHold, landingLayer: landing.map { layer in { layer()?.appKitLayer } })
        }
    }

    public enum Dismissal: Equatable {
        case common
        case noMorph
        case noneDelayed(duration: CGFloat)
        case scaleLayerToRect(CGRect, LoomPlatformLayer, LoomPlatformView, CGRect)
    }

    public struct MorphRequest {
        public var opening: Bool
        public var host: LoomPlatformView
        public var liveContent: LoomPlatformView
        public var restore: (LoomPlatformView) -> Void
        public var image: LoomPixelImage?
        public var background: LoomColor?
        public var borderWidth: CGFloat
        public var borderColor: LoomColor?
        public var cornerRadius: CGFloat
        public var controlCornerRadius: CGFloat
        public var controlCorners: LoomPlatformCorners
        public var control: CGRect
        public var modal: CGRect
        public var liveControl: (layer: LoomPlatformLayer, host: LoomPlatformView)?
        public var startingFrame: CGRect?
        public var completion: () -> Void
    }

    public struct Host {
        public var bind = LoomDocumentModal.monitorInput
        public var unbind: (LoomPlatformWindow, NSObject) -> Void = { _, owner in
            (owner as? LoomDocumentModal)?.monitor?.cancel()
        }
        public var inset: (LoomPlatformWindow) -> CGFloat = { _ in 0 }
        public var morph = LoomDocumentModal.engineMorph
        public var controlShape = { (view: LoomPlatformView) in LoomModalMorph.controlShape(view) }
        public var floatsAbove: (LoomPlatformView) -> Bool = { _ in false }
        public var arrowCursor = { LoomModalMorph.arrowCursor() }
        var prepare = LoomModalMorph.prepare

        public init() {}
    }

    public var containerView: LoomPlatformView { rootView.containerHost }

    public func isPresented(in window: LoomPlatformWindow) -> Bool {
        presentingWindow === window || presents?(window) == true
    }

    public static func accessibilityChildren(of view: LoomPlatformView) -> [LoomPlatformView]? {
        guard let window = view.window, window.contentView === view else { return nil }
        let siblings = view.subviews
        for id in (window.modals.answer["active"]?.asList ?? []).reversed() {
            guard let modal = window.modals.sheet(id), modal.blocksContentInteraction, modal.parentView == nil,
                  !modal.rootView.view.isHidden, let index = siblings.firstIndex(of: modal.rootView.view) else { continue }
            var visible = Array(siblings[index...])
            if let content = modal.content?.view, siblings[..<index].contains(content) { visible.insert(content, at: 0) }
            return visible
        }
        return nil
    }
}

public protocol LoomDocumentModalMorphing: AnyObject {
    var isOpening: Bool { get }
    var presentedOpeningFrame: CGRect? { get }
    func retarget(to modal: CGRect, contentSize: CGSize)
    func cancel()
}

public final class LoomDocumentModal: NSObject {
    public static var host = Host()
    public static let stackDidChange = Notification.Name("ModalStackDidChange")

    static var sheets: [Int: () -> LoomDocumentModal?] = [:]
    static var live: some Sequence<LoomDocumentModal> { sheets.values.lazy.compactMap { $0() } }
    public static var presented: [LoomDocumentModal] {
        live.filter { !$0.isClosing }.sorted { $0.owner < $1.owner }
    }

    private static var nextOwner = 0
    let owner: Int
    let identity: Value
    private var hostWindow: ModalWindow { presentingWindow.modals }
    private var monitor: LoomEventMonitor?
    private var previousFocus: LoomFocusReturn?
    private var guardReturn = false
    private weak var previousOwner: AnyObject?
    public private(set) var content: LoomDocumentModalContent?
    public let rootView: LoomDocumentModalView
    public let presentingWindow: LoomPlatformWindow
    public let parentView: LoomPlatformView?
    public var presents: ((LoomPlatformWindow) -> Bool)?
    private var parent: LoomPlatformView? { parentView ?? presentingWindow.contentView }
    private let morphSource: (() -> LoomPlatformView?)?
    private let morphRegion: (() -> Region?)?
    private weak var heldSource: LoomPlatformView?
    public let animated: Bool
    public let isOverlay: Bool
    public let blocksContentInteraction: Bool
    public private(set) var isClosing = false
    private var sourceHold: (id: Int, restore: () -> Void)?
    public var attachment: AnyObject?
    public var hostState: AnyObject?

    private let appear: LoomModalAppear
    private let morphSnapshot: (image: LoomPixelImage, screenRect: CGRect)?
    private var morph: LoomDocumentModalMorphing?
    private var regionHold: ((Bool) -> Void)?
    private var heldRegionLands = false
    private typealias Shape = (rect: CGRect, radius: CGFloat, corners: LoomPlatformCorners)
    private var openingShape: Shape?
    private var openingImage: LoomPixelImage?
    public private(set) var size: CGSize
    private var layerMotion: Double?
    private var pendingUpdate: (values: [String: Value], animate: Bool, resizing: Bool)?
    private var wasShown = false, isWaiting = false
    private var stopWaiting: (() -> Void)?

    public init(content: LoomDocumentModalContent, window: LoomPlatformWindow, animated: Bool = true, isOverlay: Bool = false, appear: LoomModalAppear = .bottomToCenter, parentView: LoomPlatformView? = nil, morphSource: (() -> LoomPlatformView?)? = nil, morphSnapshot: (image: LoomPixelImage, screenRect: CGRect)? = nil, morphRegion: (() -> Region?)? = nil, hostState: AnyObject? = nil) {
        (presentingWindow, self.parentView) = (window, parentView)
        (self.morphSource, self.morphRegion) = (morphSource, morphRegion)
        (self.hostState, self.content) = (hostState, content)
        (self.appear, self.morphSnapshot) = (appear, morphSnapshot)
        (self.animated, self.isOverlay) = (animated, isOverlay)
        let traits = content.modalTraits, host = window.modals
        Self.nextOwner += 1
        owner = Self.nextOwner
        identity = .list([host.id, .int(owner), .int(1)])
        let bounds = (parentView ?? window.contentView)?.bounds ?? content.modalFrame
        let bind: [Value] = [.bool(traits.handlesEvents), .bool(traits.handlesAllEvents), .bool(traits.redirectsMouse),
                             .bool(isOverlay), traits.focus.map(Value.bool) ?? .null, .bool(traits.contentBelow)]
        let layout: [Value] = [Self.rectValue(bounds), .double(Self.host.inset(window)), .bool(traits.fullScreen), Self.rectValue(content.modalFrame)]
        let animation: [Value] = [.bool(animated), .bool(morphSource != nil), .bool(morphRegion != nil),
                                  .bool(traits.dynamicSize), .bool(traits.placed)]
        let root = host.ask("open", [identity, .int(host.number(parentView)), .list([]), .int(0), .list(bind),
                                    .list(layout), .bool(false), .int(0), .list(animation)])
        blocksContentInteraction = root["blocks"] == .bool(true)
        let rootFrame = root.isEmpty ? bounds : root.frame("rect")
        if !root.isEmpty { content.modalFrame = root.frame("initial") }
        rootView = LoomDocumentModalView(frame: rootFrame, chrome: content.modalChrome(bounds: rootFrame.size))
        rootView.isPassivePreview = root["preview"] == .bool(true)
        size = content.modalSize
        super.init()
        guard !root.isEmpty else {
            self.content = nil
            return
        }
        rootView.modal = self
        Self.sheets[owner] = { [weak self] in self }
        content.modalAttach(self, window: presentingWindow)
        rootView.redirectsMouse = root["pointer"] == .bool(true)
        rootView.outline = root.dimension("corner")
        rootView.onEvent = { [weak self] event, args in
            _ = self?.route(event, args)
        }
        if !traits.contentBelow {
            rootView.contentView.addSubview(content.view)
            rootView.refreshContent()
        } else {
            content.modalLoad()
        }
        func handler(_ event: String, orElse missing: KeyResult) -> (() -> KeyResult)? {
            guard root[event] == .bool(true) else { return nil }
            return { [weak self] in self?.route(event) ?? missing }
        }
        var keys = Bindings(escape: handler("escape", orElse: .invokeNext),
                            enter: handler("enter", orElse: .invokeNext), pointer: handler("pointer", orElse: .rejected))
        if root["responder"] == .bool(true) {
            keys.responder = { [weak content] in content?.modalFirstResponder() as? LoomPlatformResponder }
        }
        if case let .record(input) = root["anyKey"] {
            keys.any = { [weak self] in self?.perform(input, []) ?? .rejected }
        }
        Self.host.bind(presentingWindow, self, keys, content)
        NotificationCenter.default.post(name: Self.stackDidChange, object: presentingWindow)
    }

    deinit {
        stopWaiting?()
        if content != nil {
            gone()
            if !isClosing { NotificationCenter.default.post(name: Self.stackDidChange, object: presentingWindow) }
        }
    }

    public func route(_ event: String, _ args: [Value] = []) -> KeyResult {
        guard let content else { return .invokeNext }
        let traits = content.modalTraits
        let loading = LoomSurfaceValues.field(rootView.value("footer") ?? .null, "loading")?.isTruthy == true
        let policy = Value.list([.bool(traits.closable), .bool(traits.accepts), .bool(traits.cancels), .bool(loading)])
        return perform(hostWindow.ask("route", [identity, .string(event), policy]), args)
    }

    private func perform(_ input: LoomRecord, _ args: [Value]) -> KeyResult {
        guard let content else { return .invokeNext }
        guard let action = input["action"]?.asString else { return .invokeNext }
        let result = action == "ignore" ? nil : content.modalPerform(action, args, in: self)
        if input["handBack"] == .bool(true), isClosing, guardReturn { handBackKeyboard() }
        return result ?? (input["consume"] == .bool(true) ? .invoked : .rejected)
    }

    private static func focusOwner(_ host: LoomFocusHost?) -> AnyObject? {
        (host as? LoomView)?.documentTextInput ?? host
    }

    func contains(_ host: LoomFocusHost) -> Bool {
        host.isInside(rootView.view) || content.map { host.isInside($0.view) } == true
    }

    private func reportFocus(saving: Bool = false) {
        let focus = presentingWindow.currentFocus
        let owner = Self.focusOwner(focus.host)
        if saving {
            previousFocus = focus
            previousOwner = owner
        }
        let inside = focus.host.flatMap { host in
            Self.live.filter { $0.presentingWindow === presentingWindow && $0.contains(host) }
                .max { $0.owner < $1.owner }
        }
        let target = focus.host.map { host in
            Value.list([hostWindow.id, .int(hostWindow.number(host)), .int(hostWindow.number(owner))])
        } ?? hostWindow.id
        hostWindow.ask("focus", [target, inside?.identity ?? .null])
    }

    public func handBackKeyboard() {
        guard isClosing, content != nil else { return }
        reportFocus()
        let answer = hostWindow.ask("handBack", [identity, .bool(presentingWindow.isKeyWindow)])
        bindClosing { .invoked }
        apply(answer)
    }

    private func bindClosing(enter: (() -> KeyResult)? = nil) {
        Self.host.unbind(presentingWindow, self)
        guard let content, enter != nil || !rootView.isPassivePreview else { return }
        Self.host.bind(presentingWindow, self, Bindings(enter: enter, closingPress: { [weak self] in self?.finishClosing() }), content)
    }

    private func detach() {
        guard content != nil else { return }
        Self.host.unbind(presentingWindow, self)
        content?.view.removeFromSuperview()
        content?.modalDidDisappear()
        content?.modalAttach(nil, window: presentingWindow)
        gone()
        content = nil
        presents = nil
        attachment = nil
    }

    public func resize(to size: CGSize, animated: Bool = true, values extra: [String: Value] = [:]) {
        guard let content else { return }
        let smallest = Self.metrics.dimension("smallest"), animates = animated && morph?.isOpening != true
        self.size = CGSize(width: max(smallest, size.width), height: max(smallest, size.height))
        apply(extra.merging(["requested": Self.requested(self.size)]) { $1 }, animate: animates, resizing: true)
        content.modalDidResize(self.size, animated: animates)
    }

    public func apply(_ values: [String: Value], animate: Bool = false, resizing: Bool = false) {
        guard content != nil else { return }
        if rootView.loomView.isUpdating {
            let merged = pendingUpdate?.values.merging(values) { _, new in new } ?? values
            pendingUpdate = (merged, animate, resizing)
            return
        }
        let style = Self.metrics
        let duration = animate ? Double(style.dimension("resize")) : nil
        let curveName = style.layoutName("resizeCurve")
        let before = rootView.pageFrame.size
        rootView.set(values, animation: duration.map {
            ($0, LoomCurve(kind: .timing(curveName), duration: $0, delay: 0))
        })
        let page = rootView.pageFrame.size
        guard let content, page != .zero, before != page || (resizing && content.view.frame.size != page) else { return }
        if let morph, morph.isOpening { morph.retarget(to: rootView.containerFrame, contentSize: rootView.clipFrame.size) }
        content.modalLayout(CGRect(origin: .zero, size: page), duration: duration, curve: curveName)
        rootView.refreshContent()
    }

    private var reportedChrome: [Value] = []

    func chromeUpdated(appeared: Bool = false) {
        guard !isClosing else { return }
        let inset = Self.host.inset(presentingWindow)
        let visible = appeared || reportedChrome.last == .bool(true)
        let covers = visible && parent.map { rootView.hides($0.bounds.insetBy(dx: inset, dy: inset)) } == true
        let chrome: [Value] = [identity, .bool(rootView.value("full")?.isTruthy == true),
                               .bool(rootView.value("blur")?.isTruthy == true), .double(rootView.value("dimAlpha")?.asDouble ?? 0),
                               .bool(covers), .bool(rootView.view.isHidden), .bool(visible)]
        if chrome != reportedChrome {
            reportedChrome = chrome
            hostWindow.ask("chrome", chrome)
        }
        guard let pendingUpdate, !rootView.loomView.isUpdating else { return }
        self.pendingUpdate = nil
        apply(pendingUpdate.values, animate: pendingUpdate.animate, resizing: pendingUpdate.resizing)
    }

    public func show() {
        guard let content, !wasShown, !isClosing else { return }
        (wasShown, isWaiting) = (true, true)
        let stop = content.modalWhenReady { [weak self] in
            guard let self, self.isWaiting, !self.isClosing, let content = self.content else { return }
            self.isWaiting = false
            if !self.rootView.isPassivePreview { Self.host.arrowCursor() }
            self.present(content)
        }
        if isClosing { stop() } else { stopWaiting = stop }
    }

    public func dismiss(_ dismissal: Dismissal = .common, before: (() -> Void)? = nil) {
        guard !isClosing else { return }
        isClosing = true
        reportFocus()
        stopWaiting?()
        stopWaiting = nil
        bindClosing()
        content?.modalWillDisappear()
        var delay: CGFloat?
        if case let .noneDelayed(duration) = dismissal { delay = duration }
        let background = rootView
        let plan = hostWindow.ask("close", [identity, .bool(presentingWindow.isKeyWindow),
                                             .bool(dismissal == .common), .bool(LoomModalMorph.reduceMotion())])
        handOverDim(plan, closing: true, animated: delay == nil)
        apply(plan)
        guardReturn = plan["guardReturn"] == .bool(true)
        NotificationCenter.default.post(name: Self.stackDidChange, object: presentingWindow)
        before?()
        if plan["stored"] == .bool(true), let landing = landing(plan) {
            if landing.live == nil {
                rootView.play("dismiss", [.string("morph"), .null])
            }
            startMorph(landing.shape, image: landing.image, liveControl: landing.live) { [weak self, weak background] in
                guard let self, let background else {
                    background?.view.removeFromSuperview()
                    return
                }
                if landing.live != nil {
                    self.finishClosing()
                    return
                }
                background.play("dismiss", [.string("morphEnd"), .null], moving: [("chrome", background.view)], holdsLastFrame: true) { [weak background] in
                    background?.view.removeFromSuperview()
                }
                self.detach()
            }
            return
        }
        if heldRegionLands {
            morph?.cancel()
            morph = nil
        }
        let leave = { [weak self, weak background] in
            background?.view.removeFromSuperview()
            self?.detach()
        }
        if let delay {
            DispatchQueue.main.asyncAfter(deadline: .now() + Double(delay), execute: leave)
            return
        }
        background.play("dismiss", [.string("common"), layerMotion.map(Value.double) ?? .null], moving: background.windowMotion, holdsLastFrame: true, completion: leave)
        if case let .scaleLayerToRect(destination, flying, source, rect) = dismissal { background.fly(flying, from: rect, of: source, to: destination) }
    }

    private var morphBorder: (width: CGFloat, color: LoomColor?) {
        guard let style = rootView.loomView.visualStyle(ofElement: "modal.container"), style.borderWidth > 0, let ref = style.borderColor else { return (0, nil) }
        let color = rootView.loomView.theme.color(ref, default: "clear")
        return color.alpha > 0 ? (style.borderWidth, color) : (0, nil)
    }

    private func restoreContainer(_ view: LoomHost) {
        rootView.isMorphing = false
        rootView.reattachContainer(view)
        rootView.set(["morphing": .bool(false)])
    }

    private func finishClosing() {
        morph?.cancel()
        morph = nil
        rootView.view.removeFromSuperview()
        detach()
    }

    private func gone() {
        if isClosing { reportFocus() }
        let answer = hostWindow.ask("gone", [identity, .bool(presentingWindow.isKeyWindow)])
        apply(answer)
        Self.sheets[owner] = nil
        if !isClosing { handOverDim(answer, closing: true, animated: false) }
    }

    private func apply(_ answer: LoomRecord) {
        if answer["release"]?.asInt != nil {
            sourceHold?.restore()
            sourceHold = nil
        }
        if answer["restore"]?.asList != nil, let previousOwner,
           let target = previousFocus?.target(in: presentingWindow, allowing: {
               Self.focusOwner($0) === previousOwner && hostWindow.sheet(hostWindow.answer["top"])?.contains($0) != false
           }) {
            _ = presentingWindow.focus(target)
        }
        if case let .bool(hold) = answer["regionHold"] {
            regionHold?(hold)
            if !hold { regionHold = nil }
        }
    }

    private func handOverDim(_ answer: LoomRecord, closing: Bool, animated: Bool) {
        hostWindow.sheet(answer["dimmed"])?.rootView.play("handOver", [
            .bool(closing), rootView.value("dimAlpha") ?? .null, Self.dimDuration(closing: closing, animated: animated)
        ])
    }

    static func offersMorph(_ view: LoomPlatformView, _ rect: @autoclosure () -> CGRect, in window: LoomPlatformWindow, held: Bool = false) -> Bool {
        view.window === window && (held || !view.isHiddenOrHasHiddenAncestor) && usable(rect())
    }

    private func source(_ plan: LoomRecord) -> LoomPlatformView? {
        guard plan["source"] == .bool(true), let view = morphSource?(),
              Self.offersMorph(view, view.bounds, in: presentingWindow, held: view === heldSource) else { return nil }
        return view
    }

    private func region(_ plan: LoomRecord) -> Region? {
        guard plan["region"] == .bool(true), let region = morphRegion?(),
              Self.offersMorph(region.view, region.rect, in: presentingWindow) else { return nil }
        return region
    }

    private func landing(_ plan: LoomRecord) -> (shape: Shape, image: LoomPixelImage?, live: (layer: LoomPlatformLayer, host: LoomPlatformView)?)? {
        let view = source(plan)
        let region = view == nil ? region(plan) : nil
        let live = region?.landingLayer
        let frame = rootView.containerHost.frame
        var layer: LoomPlatformLayer?
        if let live, Self.planner.evaluate("modalLive", [.bool(heldRegionLands), .double(frame.width), .double(frame.height)])["ask"] == .bool(true) {
            layer = live()
        }
        let destination: [Value] = [.bool(view != nil || region != nil), .bool(live != nil),
                                    .bool(layer != nil), .bool(openingShape != nil), .bool(openingImage != nil)]
        let answer = hostWindow.ask("landing", [identity, .list(destination)])
        apply(answer)
        let target = answer["landing"]?.asString
        switch target {
        case "picture": return openingShape.map { ($0, openingImage, nil) }
        case "live", "shape":
            let host = rootView.loomView
            if let view {
                let rect = host.convert(view.bounds, from: view)
                let shape = Self.host.controlShape(view)
                return ((rect, shape.radius, shape.corners), openingImage, nil)
            }
            guard let region else { return nil }
            let shape = (host.convert(region.rect, from: region.view), region.cornerRadius, LoomModalMorph.allCorners)
            if target == "live" { return (shape, nil, layer.map { ($0, region.view) }) }
            return (shape, openingImage, nil)
        default: return nil
        }
    }

    private func startMorph(_ shape: Shape, image: LoomPixelImage?,
                            liveControl: (layer: LoomPlatformLayer, host: LoomPlatformView)? = nil, onClose: (() -> Void)? = nil) {
        let opening = onClose == nil
        guard !opening || content != nil else { return }
        let border = morphBorder
        let startingFrame = liveControl == nil ? nil : morph?.presentedOpeningFrame
        if !opening { morph?.cancel() }
        rootView.isMorphing = true
        rootView.set(["morphing": .bool(true)])
        let request = MorphRequest(opening: opening, host: rootView.loomView, liveContent: rootView.containerHost, restore: { [weak self] view in self?.restoreContainer(view) },
            image: image, background: content?.modalBackgroundColor, borderWidth: border.width, borderColor: border.color,
            cornerRadius: content?.modalCornerRadius ?? Self.metrics.dimension("morphCorner"), controlCornerRadius: shape.radius, controlCorners: shape.corners,
            control: shape.rect, modal: rootView.containerFrame, liveControl: liveControl, startingFrame: startingFrame, completion: { [weak self] in
                self?.morph = nil
                onClose?()
            })
        morph = Self.host.morph(request)
        if morph == nil {
            if opening { restoreContainer(rootView.containerHost) }
            else { rootView.isMorphing = false }
        }
    }

    private func applySize(_ mode: String, _ size: CGSize) {
        switch mode {
        case "measure": content?.modalMeasure(size)
        case "window": resize(to: size, animated: false)
        case "clip": resize(to: rootView.clipFrame.size, animated: false)
        default: break
        }
    }

    public static var layerDuration: Double?

    private func present(_ content: LoomDocumentModalContent) {
        guard let view = parent else { return }
        let traits = content.modalTraits, contentView = content.view
        let plan = hostWindow.ask("present", [identity, .string(appear.planKind), .bool(LoomModalMorph.reduceMotion()),
                                              Self.layerDuration.map(Value.double) ?? .null])
        guard !plan.isEmpty else { return }
        let source = self.source(plan)
        let shared = source.flatMap { button in Self.live.first { $0.heldSource === button }?.sourceHold }
        let floating = view.subviews.filter(Self.host.floatsAbove).map { Value.int(hostWindow.number($0)) }
        chromeUpdated()
        reportFocus(saving: true)
        let root = hostWindow.ask("ready", [identity, source.map { _ in .int(shared?.id ?? owner) } ?? .null,
                                            traits.focus.map(Value.bool) ?? .null, .list(floating),
                                            Self.rectValue(view.bounds), .double(Self.host.inset(presentingWindow))])
        guard !root.isEmpty else { return }
        func revealStandaloneContent() {
            let revealContent = Self.host.prepare([contentView]) {
                view.addSubview(contentView)
                let placement = Self.planner.evaluate("modalStandalone", [Self.rectValue(view.frame), Self.rectValue(contentView.frame)])
                contentView.place(at: placement.frame("rect").origin)
            }
            revealContent()
            if animated {
                rootView.play("reveal", [], moving: [("content", contentView)])
            }
        }
        if plan["standalone"] == .string("below") { revealStandaloneContent() }
        content.modalWillAppear()
        rootView.frame = root.frame("rect")
        rootView.outline = root.dimension("corner")
        if plan["measure"] == .bool(true) { content.modalMeasure(rootView.bounds.size) }
        if rootView.loomView.hasPendingUpdate {
            LoomDocumentModalView.joinRunLoopCommit()
            rootView.loomView.updateNow()
        }
        rootView.containerHost.frame = rootView.containerFrame
        applySize(plan.layoutName("initial"), rootView.bounds.size)
        layerMotion = plan["layer"]?.asDouble
        let morphSourceView = root["motion"] == .string("grow") ? source : nil
        var sourceRegion: Region?
        let morphStaticSource = root["motion"] == .string("snapshot") ? morphSnapshot ?? LoomModalMorphContext.consumeSnapshot().map { ($0.image, $0.screenRect) } : nil
        rootView.onParentResize = { [weak self] size in self?.applySize(plan.layoutName("resize"), size) }

        let belowView = root["insertBefore"]?.asInt.flatMap { owner in
            Self.sheets[owner]?()?.rootView.view ?? view.subviews.first { hostWindow.number($0) == owner }
        }
        let revealBackground = Self.host.prepare([rootView.view]) {
            view.addSubview(rootView.view, positioned: belowView == nil ? .above : .below, relativeTo: belowView)
            handOverDim(root, closing: false, animated: animated)
        }
        if let morphSourceView {
            let sourceRect = rootView.loomView.convert(morphSourceView.bounds, from: morphSourceView)
            let displayedRect = rootView.loomView.convert(LoomModalMorph.displayedBounds(morphSourceView), from: morphSourceView)
            openingImage = LoomModalMorph.controlImage(morphSourceView)
            let shape = Self.host.controlShape(morphSourceView)
            openingShape = (sourceRect, shape.radius, shape.corners)
            startMorph((displayedRect, shape.radius, shape.corners), image: openingImage)
        } else if root["motion"] == .string("region"), let region = region(plan) {
            sourceRegion = region
            let sourceRect = rootView.loomView.convert(region.rect, from: region.view)
            openingImage = LoomModalMorph.controlImage(region.view, rect: region.rect)
            let shape = (sourceRect, region.cornerRadius, LoomModalMorph.allCorners)
            openingShape = region.landingLayer == nil ? shape : nil
            startMorph(shape, image: openingImage)
        } else if let morphStaticSource {
            let sourceRect = rootView.loomView.convert(presentingWindow.rect(fromScreen: morphStaticSource.screenRect), from: nil)
            startMorph((sourceRect, 0, LoomModalMorph.allCorners), image: morphStaticSource.image)
        }
        if plan["standalone"] == .string("above") { revealStandaloneContent() }
        regionHold = sourceRegion?.onHold
        let started = hostWindow.ask("started", [identity, .bool(morph != nil), .bool(regionHold != nil)])
        heldRegionLands = sourceRegion?.landingLayer != nil && started["regionHold"] == .bool(true)
        if morph != nil, let morphSourceView {
            heldSource = morphSourceView
            sourceHold = shared
            if let id = started["hide"]?.asInt { sourceHold = (id, Self.hideSource(morphSourceView)) }
        }
        apply(started)
        if case let .bool(takesFocus) = root["takeFocus"] {
            let responder = takesFocus ? content.modalFirstResponder() : nil
            presentingWindow.makeFirstResponder(responder as? LoomPlatformResponder)
        }
        if !animated { content.modalDidAppear(false) }
        revealBackground()
        if animated {
            let motion = Self.styled("enterSheet", [.string(appear.planKind), .bool(traits.fullScreen), .bool(morph == nil && plan["ordinary"] == .bool(true)),
                .bool(traits.visualEffect), appear.planSource, Self.rectValue(containerView.frame)])
            rootView.play("present", [motion["body"] ?? .null, layerMotion.map(Value.double) ?? .null], moving: rootView.windowMotion) { [weak self] in
                guard let self, !self.isClosing else { return }
                self.content?.modalDidAppear(true)
                self.chromeUpdated(appeared: true)
            }
        }
        if !animated { chromeUpdated(appeared: true) }
    }

    private static func monitorInput(_ window: LoomPlatformWindow, _ owner: NSObject, _ keys: Bindings, _: LoomDocumentModalContent) {
        guard let modal = owner as? LoomDocumentModal else { return }
        modal.monitor = LoomPlatformView.input.monitor([.keyDown, .primaryDown, .secondaryDown]) { [weak modal] event in
            guard let modal, event.eventWindow === modal.presentingWindow else { return false }
            let answer = modal.hostWindow.answer, id = modal.identity
            if event.eventKind != .keyDown {
                if answer["finish"]?.asList?.contains(id) == true { keys.closingPress?() }
                return answer["keys"] == id && keys.pointer?() == .invoked
            }
            guard !modal.presentingWindow.isComposing else { return false }
            switch LoomKeyNames.navigation(event.keyCode) {
            case "escape": return answer["escape"] == id && keys.escape?() == .invoked
            case "return": return (answer["enter"] == id || answer["guard"] == id) && keys.enter?() == .invoked
            default: return answer["keys"] == id && keys.any?() == .invoked
            }
        }
    }
}
