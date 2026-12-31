import CLoomBridge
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

    struct PlatformHost {
        let morph: (MorphRequest) -> LoomDocumentModalMorphing?
        let hold: (LoomPlatformView) -> () -> Void
        let arrowCursor: () -> Void
        let prepare: ([LoomPlatformView], () -> Void) -> () -> Void
        let controlShape: (LoomPlatformView) -> (radius: CGFloat, corners: LoomPlatformCorners)
    }

    public struct Host {
        public var bind: (LoomPlatformWindow, NSObject, Bindings, LoomDocumentModalContent) -> Void
        public var unbind: (LoomPlatformWindow, NSObject) -> Void
        public var inset: (LoomPlatformWindow) -> CGFloat
        public var morph: (MorphRequest) -> LoomDocumentModalMorphing?
        public var controlShape: (LoomPlatformView) -> (radius: CGFloat, corners: LoomPlatformCorners)
        public var floatsAbove: (LoomPlatformView) -> Bool
        public var arrowCursor: () -> Void

        public init() {
            bind = LoomDocumentModal.monitorInput
            unbind = LoomDocumentModal.removeMonitor
            inset = { _ in 0 }
            let platform = LoomDocumentModal.platform
            (morph, arrowCursor, controlShape) = (platform.morph, platform.arrowCursor, platform.controlShape)
            floatsAbove = { _ in false }
        }

        func reduceMotion() -> Bool { LoomModalMorph.reduceMotion() }
    }

    public var containerView: LoomPlatformView { rootView.containerHost }

    public func isPresented(in window: LoomPlatformWindow) -> Bool {
        presentingWindow === window || presents?(window) == true
    }

    public static func isOverlayRoot(_ view: LoomPlatformView) -> Bool {
        LoomDocumentModalView.of(view)?.isOverlay == true
    }

    public static func accessibilityChildren(of view: LoomPlatformView) -> [LoomPlatformView]? {
        let subviews = view.subviews
        for modal in presented.reversed() where modal.parentView == nil && modal.presentingWindow.contentView === view {
            let root = modal.rootView
            if let visible = accessibilityChildren(in: subviews, root: root.view, passive: !modal.blocksContentInteraction,
                                                   hidden: root.view.isHidden, content: modal.content?.view) {
                return visible
            }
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
    static var prepareViews = platform.prepare
    public static let stackDidChange = Notification.Name("ModalStackDidChange")

    private static var stack = ModalStack<LoomDocumentModal>()

    public static var presented: [LoomDocumentModal] { stack.presented }

    public private(set) var content: LoomDocumentModalContent?
    public let rootView: LoomDocumentModalView
    public let presentingWindow: LoomPlatformWindow
    public let parentView: LoomPlatformView?
    public var presents: ((LoomPlatformWindow) -> Bool)?
    private var parent: LoomHost? { parentView ?? presentingWindow.contentView }
    private let morphSource: (() -> LoomPlatformView?)?
    private let morphRegion: (() -> Region?)?
    private weak var heldSource: LoomPlatformView?
    public let animated: Bool
    public let isOverlay: Bool
    public let blocksContentInteraction: Bool
    public private(set) var isClosing = false
    private var hasAppeared = false
    private var coversWindow = false { didSet { if coversWindow != oldValue { parent.map { Self.refreshPlayback(in: $0) } } } }
    private var previousFocus: LoomFocusReturn?
    private weak var previousOwner: AnyObject?
    public var attachment: AnyObject?
    public var hostState: AnyObject?

    private let appear: LoomModalAppear
    private let morphSnapshot: (image: LoomPixelImage, screenRect: CGRect)?
    private var morph: LoomDocumentModalMorphing?
    private var releaseHold: (() -> Void)?
    private var heldRegionLands = false
    private typealias Shape = (rect: CGRect, radius: CGFloat, corners: LoomPlatformCorners)
    private var openingShape: Shape?
    private var openingImage: LoomPixelImage?
    private var contentSize: CGSize
    private var layerMotion: Double?
    private var pendingUpdate: (values: [String: Value], animate: Bool, resizing: Bool)?
    private var wasShown = false, isWaiting = false
    private var stopWaiting: (() -> Void)?

    public var size: CGSize { contentSize }

    public init(content: LoomDocumentModalContent, window: LoomPlatformWindow, animated: Bool = true, isOverlay: Bool = false, appear: LoomModalAppear = .bottomToCenter, parentView: LoomPlatformView? = nil, morphSource: (() -> LoomPlatformView?)? = nil, morphSnapshot: (image: LoomPixelImage, screenRect: CGRect)? = nil, morphRegion: (() -> Region?)? = nil, hostState: AnyObject? = nil) {
        (presentingWindow, self.parentView) = (window, parentView)
        (self.morphSource, self.morphRegion) = (morphSource, morphRegion)
        (self.hostState, self.content) = (hostState, content)
        (self.appear, self.morphSnapshot) = (appear, morphSnapshot)
        (self.animated, self.isOverlay) = (animated, isOverlay)
        let traits = content.modalTraits, bindings = Self.bindings(traits, overlay: isOverlay)
        blocksContentInteraction = bindings["blocks"] == .bool(true)
        let root = Self.root((parentView ?? window.contentView)?.bounds ?? content.modalFrame, window, content)
        content.modalFrame = root.frame("initial")
        let rootFrame = root.frame("rect")
        rootView = LoomDocumentModalView(frame: rootFrame, chrome: content.modalChrome(bounds: rootFrame.size))
        rootView.isPassivePreview = bindings["preview"] == .bool(true)
        contentSize = content.modalSize
        super.init()
        content.modalAttach(self, window: presentingWindow)
        rootView.isOverlay = isOverlay
        rootView.redirectsMouse = traits.redirectsMouse
        rootView.outline = root.dimension("corner")
        rootView.onUpdate = { [weak self] in self?.chromeUpdated() }
        rootView.onEvent = { [weak self] event, args in
            _ = self?.route(event, args)
        }
        if !traits.contentBelow {
            rootView.contentView.addHost(content.view)
            rootView.refreshContent()
        } else {
            content.modalLoad()
        }
        func handler(_ event: String, orElse missing: KeyResult) -> (() -> KeyResult)? {
            guard bindings[event] == .bool(true) else { return nil }
            return { [weak self] in self?.route(event) ?? missing }
        }
        var keys = Bindings(any: handler("any", orElse: .rejected), escape: handler("escape", orElse: .invokeNext),
                            enter: handler("enter", orElse: .invokeNext), pointer: handler("pointer", orElse: .rejected))
        if bindings["responder"] == .bool(true) {
            keys.responder = { [weak content] in content?.modalFirstResponder() as? LoomPlatformResponder }
        }
        Self.host.bind(presentingWindow, self, keys, content)
        Self.stack.push(self)
        NotificationCenter.default.post(name: Self.stackDidChange, object: presentingWindow)
    }

    deinit {
        releaseSource()
        stopWaiting?()
        if !isClosing { unregister(animated: false) }
    }

    public func route(_ event: String, _ args: [Value] = []) -> KeyResult {
        guard let content else { return .invokeNext }
        let mayCancel = !isClosing && ["escape", "background", "cancel"].contains(event)
        defer { if mayCancel, isClosing, previousFocus != nil { handBackKeyboard() } }
        return Self.route(event, traits: content.modalTraits, isClosing: isClosing, footer: rootView.value("footer")) {
            content.modalPerform($0, args, in: self)
        }
    }

    private static func root(_ bounds: CGRect, _ window: LoomPlatformWindow, _ content: LoomDocumentModalContent) -> LoomRecord {
        root(bounds, inset: host.inset(window), fullScreen: content.modalTraits.fullScreen, initial: content.modalFrame)
    }

    private static func focusOwner(_ host: LoomFocusHost?) -> AnyObject? {
        (host as? LoomView)?.documentTextInput ?? host
    }

    package static func allowsKeys(_ view: LoomView) -> Bool {
        guard let window = view.window else { return true }
        return stack.order(in: window).top?.contains(view) ?? true
    }

    private var activeModal: LoomDocumentModal? { Self.stack.order(in: presentingWindow).top }

    private func contains(_ host: LoomFocusHost) -> Bool {
        host.isInside(rootView.view) || content.map { host.isInside($0.view) } == true
    }

    private var canReturnFocus: Bool {
        guard let target = presentingWindow.focusTarget, target !== presentingWindow else { return true }
        return presentingWindow.currentFocus.host.map(contains) == true
    }

    private func returnFocus() {
        guard let focus = previousFocus else { return }
        previousFocus = nil
        guard presentingWindow.isKeyWindow, canReturnFocus, let previousOwner, Self.focusOwner(focus.host) === previousOwner,
              let target = focus.target(in: presentingWindow, allowing: { activeModal?.contains($0) ?? true }) else { return }
        self.focus(target)
    }

    public func handBackKeyboard() {
        guard isClosing else { return }
        Self.host.unbind(presentingWindow, self)
        bindClosing { .invoked }
        returnFocus()
    }

    private func bindClosing(enter: (() -> KeyResult)? = nil) {
        guard let content else { return }
        Self.host.bind(presentingWindow, self, Bindings(enter: enter, closingPress: { [weak self] in self?.finishClosing() }), content)
    }

    private func detach() {
        Self.host.unbind(presentingWindow, self)
        content?.view.removeFromSuperview()
        content?.modalDidDisappear()
        content?.modalAttach(nil, window: presentingWindow)
        returnFocus()
        content = nil
        presents = nil
        attachment = nil
    }

    public func resize(to size: CGSize, animated: Bool = true, values extra: [String: Value] = [:]) {
        guard let content else { return }
        let smallest = Self.metrics.dimension("smallest"), animates = animated && morph?.isOpening != true
        contentSize = CGSize(width: max(smallest, size.width), height: max(smallest, size.height))
        apply(extra.merging(["requested": Self.requested(contentSize)]) { $1 }, animate: animates, resizing: true)
        content.modalDidResize(contentSize, animated: animates)
    }

    public func apply(_ values: [String: Value], animate: Bool = false, resizing: Bool = false) {
        guard content != nil else { return }
        if rootView.loomView.isUpdating {
            let merged = pendingUpdate?.values.merging(values) { _, new in new } ?? values
            pendingUpdate = (merged, animate, resizing)
            return
        }
        let style = Self.metrics
        let duration = Double(style.dimension("resize"))
        let curveName = style.layoutName("resizeCurve")
        let curve = LoomCurve(kind: .timing(curveName), duration: duration, delay: 0)
        let before = rootView.pageFrame.size
        rootView.set(values, animation: animate ? (duration, curve) : nil)
        layOut(from: before, resizing: resizing, duration: animate ? duration : nil, curveName)
    }

    static func covers(_ view: LoomPlatformView) -> Bool {
        stack.contains { $0.coversWindow && $0.rootView.view.lies(over: view) }
    }

    private static func refreshPlayback(in host: LoomHost) {
        for view in host.childHosts { refreshPlayback(in: view) }
        (host as? LoomView)?.refreshInlinePlayback()
    }

    private func updateCover() {
        let inset = Self.host.inset(presentingWindow)
        coversWindow = hasAppeared && !isClosing && parent.map { rootView.hides($0.bounds.insetBy(dx: inset, dy: inset)) } == true
    }

    private func chromeUpdated() {
        updateCover()
        guard let pendingUpdate, !rootView.loomView.isUpdating else { return }
        self.pendingUpdate = nil
        apply(pendingUpdate.values, animate: pendingUpdate.animate, resizing: pendingUpdate.resizing)
    }

    private func layOut(from before: CGSize, resizing: Bool, duration: Double?, _ curveName: String) {
        let page = rootView.pageFrame.size
        guard let content, page != .zero, before != page || (resizing && content.view.frame.size != page) else { return }
        if let morph, morph.isOpening { morph.retarget(to: rootView.containerFrame, contentSize: rootView.clipFrame.size) }
        content.modalLayout(CGRect(origin: .zero, size: page), duration: duration, curve: curveName)
        rootView.refreshContent()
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
        if activeModal !== self || !canReturnFocus { previousFocus = nil }
        stopWaiting?()
        stopWaiting = nil
        Self.host.unbind(presentingWindow, self)
        if !rootView.isPassivePreview { bindClosing() }
        content?.modalWillDisappear()
        var delay: CGFloat?
        if case let .noneDelayed(duration) = dismissal { delay = duration }
        unregister(animated: delay == nil)
        before?()
        let background = rootView, traits = content?.modalTraits, layer = layerMotion.map(Value.double) ?? .null
        let plan = Self.evaluate("modalLanding", [.bool(dismissal == .common), .bool(animated), .bool(LoomModalMorph.reduceMotion()),
            .bool(traits?.fullScreen == true), .bool(traits?.contentBelow == true), layer, .bool(morphSource != nil), .bool(morphRegion != nil)])
        if plan["stored"] == .bool(true), let landing = landing(plan) {
            let liveControl = landing.live
            if liveControl == nil {
                rootView.play("dismiss", [.string("morph"), .null])
            }
            let border = morphBorder
            let startingFrame = liveControl != nil ? morph?.presentedOpeningFrame : nil
            morph?.cancel()
            rootView.isMorphing = true
            rootView.set(["morphing": .bool(true)])
            let request = MorphRequest(opening: false, host: rootView.loomView, liveContent: rootView.containerHost, restore: { [weak self] view in self?.restoreContainer(view) },
                image: landing.image, background: content?.modalBackgroundColor, borderWidth: border.width, borderColor: border.color,
                cornerRadius: content?.modalCornerRadius ?? Self.metrics.dimension("morphCorner"), controlCornerRadius: landing.shape.radius, controlCorners: landing.shape.corners,
                control: landing.shape.rect, modal: rootView.containerFrame, liveControl: liveControl, startingFrame: startingFrame, completion: { [weak self, weak background] in
                    guard let self else {
                        background?.view.removeFromSuperview()
                        return
                    }
                    self.morph = nil
                    if liveControl != nil {
                        self.finishClosing()
                        return
                    }
                    self.releaseSource()
                    if let background {
                        background.play("dismiss", [.string("morphEnd"), .null], moving: [("chrome", background.view)], holdsLastFrame: true) { [weak background] in
                            background?.view.removeFromSuperview()
                        }
                    }
                    self.detach()
                })
            morph = Self.host.morph(request)
            if morph == nil {
                rootView.isMorphing = false
            }
            return
        }
        if heldRegionLands {
            morph?.cancel()
            morph = nil
        }
        releaseSource()
        let leave = { [weak self, weak background] in
            background?.view.removeFromSuperview()
            self?.detach()
        }
        if let delay {
            DispatchQueue.main.asyncAfter(deadline: .now() + Double(delay), execute: leave)
            return
        }
        background.play("dismiss", [.string("common"), layer], moving: background.windowMotion, holdsLastFrame: true, completion: leave)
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
        releaseSource()
        rootView.view.removeFromSuperview()
        detach()
    }

    private func releaseSource() {
        let release = releaseHold
        releaseHold = nil
        heldRegionLands = false
        heldSource = nil
        release?()
    }

    private func unregister(animated: Bool) {
        coversWindow = false
        handOverDim(closing: true, animated: animated)
        Self.stack.remove(self)
        if isClosing, activeModal != nil { returnFocus() }
        NotificationCenter.default.post(name: Self.stackDidChange, object: presentingWindow)
    }

    private func handOverDim(closing: Bool, animated: Bool) {
        let order = Self.stack.order(in: presentingWindow, changing: self, closing: closing)
        for (modal, isShown) in order.blurs { modal.rootView.set(["blurShown": .bool(isShown)]) }
        order.dimmed?.rootView.play("handOver", [.bool(closing), rootView.value("dimAlpha") ?? .null, Self.dimDuration(closing: closing, animated: animated)])
    }

    private func focus(_ target: LoomFocusTarget?) {
        presentingWindow.makeFirstResponder(target as? LoomPlatformResponder)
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
        if let live, Self.evaluate("modalLive", [.bool(heldRegionLands), .double(frame.width), .double(frame.height)])["ask"] == .bool(true) {
            layer = live()
        }
        let target = Self.evaluate("modalLandingTarget", [.bool(view != nil || region != nil), .bool(live != nil),
            .bool(layer != nil), .bool(openingShape != nil), .bool(openingImage != nil)]).layoutName("target")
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

    private func startMorph(from rect: CGRect, image: LoomPixelImage?, cornerRadius: CGFloat, corners: LoomPlatformCorners) {
        guard let content else { return }
        let border = morphBorder
        rootView.isMorphing = true
        rootView.set(["morphing": .bool(true)])
        let request = MorphRequest(opening: true, host: rootView.loomView, liveContent: rootView.containerHost, restore: { [weak self] view in self?.restoreContainer(view) },
            image: image, background: content.modalBackgroundColor, borderWidth: border.width, borderColor: border.color,
            cornerRadius: content.modalCornerRadius, controlCornerRadius: cornerRadius, controlCorners: corners,
            control: rect, modal: rootView.containerFrame, liveControl: nil, startingFrame: nil, completion: { [weak self] in
                self?.morph = nil
            })
        morph = Self.host.morph(request)
        if morph == nil {
            restoreContainer(rootView.containerHost)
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
        let plan = Self.evaluate("modalPresentation", [.string(appear.planKind), .bool(animated), .bool(LoomModalMorph.reduceMotion()),
            .bool(traits.fullScreen), .bool(traits.contentBelow), .bool(isOverlay), Self.layerDuration.map(Value.double) ?? .null,
            .bool(morphSource != nil), .bool(morphRegion != nil), .bool(traits.dynamicSize), .bool(traits.placed)])
        func revealStandaloneContent() {
            let revealContent = Self.prepareViews([contentView]) {
                view.addHost(contentView)
                let placement = Self.evaluate("modalStandalone", [Self.rectValue(view.frame), Self.rectValue(contentView.frame)])
                contentView.place(at: placement.frame("rect").origin)
            }
            revealContent()
            if animated {
                rootView.play("reveal", [], moving: [("content", contentView)])
            }
        }
        if plan["standalone"] == .string("below") { revealStandaloneContent() }
        let root = Self.root(view.bounds, presentingWindow, content)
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
        let morphSourceView = source(plan)
        var sourceRegion: Region?
        let morphStaticSource = plan["snapshot"] == .bool(true) ? morphSnapshot ?? LoomModalMorphContext.consumeSnapshot().map { ($0.image, $0.screenRect) } : nil
        rootView.onParentResize = { [weak self] size in self?.applySize(plan.layoutName("resize"), size) }

        let siblings = isOverlay ? nil : view.appKitView?.subviews
        let belowView = siblings?.first(where: Self.isOverlayRoot) ?? siblings?.first(where: Self.host.floatsAbove)

        let background = rootView
        let presentedContainer = containerView
        let revealBackground = Self.prepareViews([background.view]) {
            view.addHost(background.view, below: belowView)
            handOverDim(closing: false, animated: animated)
        }
        if let morphSourceView {
            let sourceRect = rootView.loomView.convert(morphSourceView.bounds, from: morphSourceView)
            let displayedRect = rootView.loomView.convert(LoomModalMorph.displayedBounds(morphSourceView), from: morphSourceView)
            openingImage = LoomModalMorph.controlImage(morphSourceView)
            let shape = Self.host.controlShape(morphSourceView)
            openingShape = (sourceRect, shape.radius, shape.corners)
            startMorph(from: displayedRect, image: openingImage, cornerRadius: shape.radius, corners: shape.corners)
        } else if let region = region(plan) {
            sourceRegion = region
            let sourceRect = rootView.loomView.convert(region.rect, from: region.view)
            openingImage = LoomModalMorph.controlImage(region.view, rect: region.rect)
            openingShape = region.landingLayer == nil ? (sourceRect, region.cornerRadius, LoomModalMorph.allCorners) : nil
            startMorph(from: sourceRect, image: openingImage, cornerRadius: region.cornerRadius, corners: LoomModalMorph.allCorners)
        } else if let morphStaticSource {
            let sourceRect = rootView.loomView.convert(presentingWindow.rect(fromScreen: morphStaticSource.screenRect), from: nil)
            startMorph(from: sourceRect, image: morphStaticSource.image, cornerRadius: 0, corners: LoomModalMorph.allCorners)
        }
        if plan["standalone"] == .string("above") { revealStandaloneContent() }
        if let takesFocus = traits.focus, !rootView.isPassivePreview {
            previousFocus = presentingWindow.currentFocus
            previousOwner = Self.focusOwner(previousFocus?.host)
            focus(takesFocus ? content.modalFirstResponder() : nil)
        }
        if !animated { content.modalDidAppear(false) }
        revealBackground()
        if animated {
            let motion = Self.styled("enterSheet", [.string(appear.planKind), .bool(traits.fullScreen), .bool(morph == nil && plan["ordinary"] == .bool(true)),
                .bool(traits.visualEffect), appear.planSource, Self.rectValue(presentedContainer.frame)])
            background.play("present", [motion["body"] ?? .null, layerMotion.map(Value.double) ?? .null], moving: background.windowMotion) { [weak self] in
                guard let self, !self.isClosing else { return }
                self.content?.modalDidAppear(true)
                self.hasAppeared = true
                self.updateCover()
            }
        }
        if !animated {
            hasAppeared = true
            updateCover()
        }
        guard morph != nil else { return }
        if let morphSourceView {
            heldSource = morphSourceView
            releaseHold = Self.platform.hold(morphSourceView)
        } else if let sourceRegion, let onHold = sourceRegion.onHold {
            releaseHold = { onHold(false) }
            heldRegionLands = sourceRegion.landingLayer != nil
            onHold(true)
        }
    }
}

extension LoomDocumentModal {
    private static var monitors: [ObjectIdentifier: LoomEventMonitor] = [:]

    private static func monitorInput(_ window: LoomPlatformWindow, _ owner: NSObject, _ keys: Bindings, _: LoomDocumentModalContent) {
        removeMonitor(window, owner)
        monitors[ObjectIdentifier(owner)] = LoomView.input.monitor([.keyDown, .primaryDown, .secondaryDown]) { [weak window, weak owner] event in
            guard let window, let modal = owner as? LoomDocumentModal, event.eventWindow === window else { return false }
            let isKey = event.eventKind == .keyDown, key = isKey ? LoomKeyNames.navigation(event.keyCode) : nil
            guard modal.isClosing || stack.last(where: { $0.presentingWindow === window && (key == "escape" || !$0.rootView.isPassivePreview) }) === modal else { return false }
            if !isKey { keys.closingPress?() } else if window.isComposing { return false }
            return (!isKey ? keys.pointer : key == "escape" ? keys.escape : key == "return" ? keys.enter : keys.any)?() == .invoked
        }
    }

    private static func removeMonitor(_: LoomPlatformWindow, _ owner: NSObject) {
        monitors.removeValue(forKey: ObjectIdentifier(owner))?.cancel()
    }

    func member(in window: LoomPlatformWindow?, dims: Bool) -> LoomModalMember {
        func value(_ key: String) -> Value? { dims ? rootView.value(key) : nil }
        return LoomModalMember(here: presentingWindow === window, shown: window.map(isPresented(in:)) == true, closing: false, blocks: blocksContentInteraction, attached: rootView.view.isPlaced,
                        full: value("full")?.isTruthy == true, blur: value("blur")?.isTruthy == true, setsBlur: false, alpha: value("dimAlpha")?.asDouble ?? 0)
    }
}
