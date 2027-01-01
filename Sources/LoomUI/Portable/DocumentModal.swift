import Foundation
import LoomApp; import LoomCore
import LoomNavigation

extension LoomHostWindow {
    var currentFocus: LoomFocusReturn { LoomFocusReturn(focusTarget, host: focusedHost) }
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
        public var bind: (LoomPlatformWindow, NSObject, Bindings, LoomDocumentModalContent) -> Void = { _, owner, keys, _ in (owner as? LoomDocumentModal)?.sheet.listen(keys) }
        public var unbind: (LoomPlatformWindow, NSObject) -> Void = { _, owner in
            (owner as? LoomDocumentModal)?.sheet.monitor?.cancel()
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

    public static func accessibilityChildren(of view: LoomPlatformView) -> [LoomPlatformView]? { view.window?.modals.accessible(in: view) }
}

public protocol LoomDocumentModalMorphing: AnyObject {
    var isOpening: Bool { get }
    var presentedOpeningFrame: CGRect? { get }
    func retarget(to modal: CGRect, contentSize: CGSize)
    func cancel()
}

public final class LoomDocumentModal: NSObject, ModalSheetContent {
    public static var host = Host()
    public static let stackDidChange = Notification.Name("ModalStackDidChange")
    public static var layerDuration: Double?
    public static var presented: [LoomDocumentModal] {
        ModalSheet.live.filter { !$0.isClosing }.sorted { $0.owner < $1.owner }.compactMap { $0.content as? LoomDocumentModal }
    }

    let sheet: ModalSheet
    public private(set) var content: LoomDocumentModalContent?
    public let rootView: LoomDocumentModalView
    public var presentingWindow: LoomPlatformWindow { sheet.window }
    public var parentView: LoomPlatformView? { sheet.parentView }
    public var presents: ((LoomPlatformWindow) -> Bool)? { get { sheet.presents } set { sheet.presents = newValue } }
    public let animated: Bool
    public let isOverlay: Bool
    public var blocksContentInteraction: Bool { sheet.opening["blocks"] == .bool(true) }
    public var isClosing: Bool { sheet.isClosing }
    public var attachment: AnyObject?
    public var hostState: AnyObject?
    private let appear: LoomModalAppear
    public private(set) var size: CGSize
    private var pendingUpdate: (values: [String: Value], animate: Bool, resizing: Bool)?

    public init(content: LoomDocumentModalContent, window: LoomPlatformWindow, animated: Bool = true, isOverlay: Bool = false, appear: LoomModalAppear = .bottomToCenter, parentView: LoomPlatformView? = nil, morphSource: (() -> LoomPlatformView?)? = nil, morphSnapshot: (image: LoomPixelImage, screenRect: CGRect)? = nil, morphRegion: (() -> Region?)? = nil, hostState: AnyObject? = nil) {
        (self.hostState, self.content) = (hostState, content)
        (self.appear, self.animated, self.isOverlay) = (appear, animated, isOverlay)
        let traits = content.modalTraits
        let bounds = (parentView ?? window.contentView)?.bounds ?? content.modalFrame
        let bind: [Value] = [.bool(traits.handlesEvents), .bool(traits.handlesAllEvents), .bool(traits.redirectsMouse),
                             .bool(isOverlay), traits.focus.map(Value.bool) ?? .null, .bool(traits.contentBelow)]
        let layout: [Value] = [Self.rectValue(bounds), .double(Self.host.inset(window)), .bool(traits.fullScreen), Self.rectValue(content.modalFrame)]
        let animation: [Value] = [.bool(animated), .bool(morphSource != nil), .bool(morphRegion != nil),
                                  .bool(traits.dynamicSize), .bool(traits.placed)]
        sheet = ModalSheet(over: window, covering: parentView, "open", [.list([]), .int(0), .list(bind), .list(layout), .bool(false), .int(0), .list(animation)])
        (sheet.source, sheet.region, sheet.snapshot) = (morphSource, morphRegion, morphSnapshot)
        let root = sheet.opening, rootFrame = root.isEmpty ? bounds : root.frame("rect")
        if !root.isEmpty { content.modalFrame = root.frame("initial") }
        rootView = LoomDocumentModalView(frame: rootFrame, chrome: content.modalChrome(bounds: rootFrame.size))
        rootView.isPassivePreview = root["preview"] == .bool(true)
        size = content.modalSize
        super.init()
        guard !root.isEmpty else {
            self.content = nil
            return
        }
        sheet.attach(rootView.chrome, self)
        content.modalAttach(self, window: presentingWindow)
        rootView.redirectsMouse = root["pointer"] == .bool(true)
        rootView.chrome.outline = root.dimension("corner")
        rootView.onEvent = { [weak self] event, args in
            _ = self?.route(event, args)
        }
        if !traits.contentBelow {
            rootView.contentView.addSubview(content.view)
            rootView.refreshContent()
        } else {
            content.modalLoad()
        }
        sheet.bind()
    }

    public func route(_ event: String, _ args: [Value] = []) -> KeyResult { sheet.route(event, args) }

    public func show() {
        guard let content else { return }
        sheet.show(when: content.modalWhenReady)
    }

    public func dismiss(_ dismissal: Dismissal = .common, before: (() -> Void)? = nil) {
        guard !isClosing else { return }
        var delay: CGFloat?
        if case let .noneDelayed(duration) = dismissal { delay = duration }
        sheet.dismiss(common: dismissal == .common, delay: delay, before: before)
        if case let .scaleLayerToRect(destination, flying, source, rect) = dismissal { rootView.fly(flying, from: rect, of: source, to: destination) }
    }

    var policy: [Value] {
        let traits = content?.modalTraits ?? Traits()
        return [.list([.bool(traits.closable), .bool(traits.accepts), .bool(traits.cancels), .bool(rootView.chrome.field("footer", "loading")?.isTruthy == true)])]
    }
    var motion: ModalSheet.Motion {
        let traits = content?.modalTraits ?? Traits()
        return (appear.planKind, appear.planSource, traits.fullScreen, traits.visualEffect, animated, traits.focus)
    }
    var background: LoomColor? { content?.modalBackgroundColor }
    var cornerRadius: CGFloat { content?.modalCornerRadius ?? 0 }
    var responder: LoomFocusTarget? { content?.modalFirstResponder() }

    func contains(_ host: LoomFocusHost) -> Bool { content.map { host.isInside($0.view) } == true }

    func bind(_ keys: Bindings?) {
        guard let keys, let content else { return Self.host.unbind(presentingWindow, self) }
        Self.host.bind(presentingWindow, self, keys, content)
    }

    func perform(_ action: String, _ arguments: [Value]) -> KeyResult? { content?.modalPerform(action, arguments, in: self) }

    func reach(_ step: ModalSheet.Step, _ plan: LoomRecord) {
        guard let content else { return }
        switch step {
        case .opens:
            if plan["standalone"] == .string("below") { revealStandaloneContent(content.view) }
            content.modalWillAppear()
        case .measures:
            if plan["measure"] == .bool(true) { content.modalMeasure(rootView.bounds.size) }
        case .sizes:
            applySize(plan.layoutName("initial"), rootView.bounds.size)
            rootView.onParentResize = { [weak self] size in self?.applySize(plan.layoutName("resize"), size) }
        case .placed:
            if plan["standalone"] == .string("above") { revealStandaloneContent(content.view) }
        case let .appeared(animated): content.modalDidAppear(animated)
        case .updated:
            guard !isClosing, let update = pendingUpdate, !rootView.loomView.isUpdating else { return }
            pendingUpdate = nil
            apply(update.values, animate: update.animate, resizing: update.resizing)
        case .closes: content.modalWillDisappear()
        case .gone:
            content.view.removeFromSuperview()
            content.modalDidDisappear()
            content.modalAttach(nil, window: presentingWindow)
            (self.content, attachment) = (nil, nil)
        }
    }

    private func revealStandaloneContent(_ view: LoomPlatformView) {
        guard let parent = parentView ?? presentingWindow.contentView else { return }
        Self.host.prepare([view]) {
            parent.addSubview(view)
            view.place(at: Self.planner.evaluate("modalStandalone", [Self.rectValue(parent.frame), Self.rectValue(view.frame)]).frame("rect").origin)
        }()
        if animated { rootView.play("reveal", [], moving: [("content", view)]) }
    }

    public func resize(to size: CGSize, animated: Bool = true, values extra: [String: Value] = [:]) {
        guard let content else { return }
        let smallest = Self.metrics.dimension("smallest"), animates = animated && sheet.morph?.isOpening != true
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
        if let morph = sheet.morph, morph.isOpening { morph.retarget(to: rootView.containerFrame, contentSize: rootView.clipFrame.size) }
        content.modalLayout(CGRect(origin: .zero, size: page), duration: duration, curve: curveName)
        rootView.refreshContent()
    }

    private func applySize(_ mode: String, _ size: CGSize) {
        switch mode {
        case "measure": content?.modalMeasure(size)
        case "window": resize(to: size, animated: false)
        case "clip": resize(to: rootView.clipFrame.size, animated: false)
        default: break
        }
    }

    static func offersMorph(_ view: LoomPlatformView, _ rect: @autoclosure () -> CGRect, in window: LoomPlatformWindow, held: Bool = false) -> Bool {
        view.window === window && (held || !view.isHiddenOrHasHiddenAncestor) && usable(rect())
    }
}
