import Foundation
import LoomApp; import LoomCore
import LoomNavigation

extension LoomDocumentModalImageStore where Image == LoomPixelImage {
    func context(_ context: LoomUIContext) -> LoomUIContext {
        var context = context
        base = context.theme.images
        context.theme.images = { [weak self] in self?.image(named: $0) }
        return context
    }
}

public final class LoomDocumentModalView: LoomDocumentModalBase {
    public final class HostedControl: LoomNativeControl {
        public let view: LoomPlatformView
        public var mountHost: LoomHost { view }

        public init(view: LoomPlatformView) {
            self.view = view
        }

        public func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
    }

    weak var modal: LoomDocumentModal?
    public let loomView: LoomView
    public let containerHost = LoomPresentationHost(frame: .zero)
    public let contentView: LoomPlatformView
    let contentControl: LoomViewSlot
    public var redirectsMouse = false
    var isPassivePreview = false
    public var isMorphing = false
    public var onEvent: ((String, [Value]) -> Void)?
    public var onParentResize: ((CGSize) -> Void)?
    public var footerView: LoomPlatformView?
    private let imageStore = LoomDocumentModalImageStore<LoomPixelImage>()
    private var context: LoomUIContext

    public init(frame: CGRect, chrome: LoomDocumentModal.Chrome) {
        let contentView = Self.makeContentView()
        self.contentView = contentView
        contentControl = LoomViewSlot(contentView)
        imageStore.images = chrome.images
        footerView = chrome.footerView
        let chromeContext = imageStore.context(chrome.context)
        context = chromeContext
        loomView = LoomView(document: chrome.document, context: chromeContext, initialState: chrome.state, frame: CGRect(origin: .zero, size: frame.size), trust: .app, rendersInitially: false)
        super.init(frame: frame)
        view.autoresizingMask = [.width, .height]
        loomView.autoresizingMask = [.width, .height]
        loomView.nativesFollowPaintOrder = true
        loomView.usesWindowPointerForPressTarget = { $0.kind == .button }
        configureChrome()
        loomView.backgroundToken = "clear"
        loomView.acceptsFocus = false
        containerHost.followsElementFrame = true
        containerHost.blocksMisses = true
        loomView.media = { [weak self] element, _ in self?.makeMedia(element) }
        loomView.onEmit = { [weak self] event, args in self?.onEvent?(event, args) }
        loomView.onUpdate = { [weak self] _ in
            self?.syncContainer()
            self?.modal?.chromeUpdated()
        }
        view.addSubview(loomView)
        Self.joinRunLoopCommit()
        syncContainer()
        if loomView.presentationRoutes.isEmpty || loomView.hasPendingUpdate { loomView.updateNow() }
        containerHost.frame = containerFrame
    }

    #if LOOM_PORTABLE
    required convenience init(frame: CGRect) {
        self.init(frame: frame, chrome: .init(document: ContainerLayout.document, state: [:], context: LoomUIContext(theme: .light, localize: { $0 })))
    }

    public override func hitTest(_ point: CGPoint) -> LoomHostView? { super.hitTest(point).flatMap { takes($0) ? $0 : nil } }

    func takes(_ hit: LoomHostView) -> Bool { !isPassivePreview && !passesThrough(hit: hit) }

    public override func frameSizeDidChange(from previous: CGSize) {
        super.frameSizeDidChange(from: previous)
        parentDidResize()
    }
    #else
    public override var retainWhilePresented: Bool { true }
    public override var passive: Bool { isPassivePreview }
    public override var blocksScroll: Bool { !redirectsMouse }

    public override func resize(from previous: CGSize) {
        parentDidResize()
    }
    #endif

    func hides(_ area: CGRect) -> Bool {
        guard !view.isHidden, view.frame.contains(area) else { return false }
        return LoomWindowCover.hides(loomView.bounds, by: loomView.runtime.root, frame: { loomView.rect(of: $0) }, alpha: { loomView.theme.color($0, default: "clear").alpha })
    }

    func passesThrough(hit: LoomPlatformView?) -> Bool { redirectsMouse && (hit === view || hit === loomView) }

    private func parentDidResize() {
        let newSize = bounds.size
        Self.joinRunLoopCommit()
        loomView.runtime.set("bw", .double(Double(newSize.width)))
        loomView.runtime.set("bh", .double(Double(newSize.height)))
        loomView.frame = bounds
        loomView.updateNow()
        onParentResize?(newSize)
    }

    func reattachContainer(_ view: LoomHost) {
        guard view === containerHost else { return }
        attachContainerHost()
        containerHost.frame = containerFrame
    }

    public func set(_ values: [String: Value], animation: (duration: Double, curve: LoomCurve?)? = nil) {
        let runtime = loomView.runtime
        var changed = false
        for (key, value) in values where runtime.value(of: key) != value {
            runtime.set(key, value)
            changed = true
        }
        guard changed else { return }
        Self.joinRunLoopCommit()
        if let animation { loomView.runtime.animateNextFlush(animation.duration, curve: animation.curve) }
        loomView.updateNow()
    }

    public func value(_ key: String) -> Value? { loomView.runtime.value(of: key) }

    public func refreshContent() {
        prepareContentRefresh()
        if let element = loomView.element(id: "modal.content") { contentControl.applySlot(element) }
    }

    public func update(context: LoomUIContext) {
        Self.joinRunLoopCommit()
        let chromeContext = imageStore.context(context)
        self.context = chromeContext
        loomView.update(context: chromeContext)
        refreshContent()
    }

    public func reload(_ document: Document) {
        Self.joinRunLoopCommit()
        loomView.reload(context: context, document: document)
        refreshContent()
    }

    var windowMotion: [(carrier: String, target: LoomKeyframeTarget)] { [("chrome", view), ("box", containerHost)] }

    public func play(_ event: String, _ arguments: [Value], onto elements: [String: [String]] = [:],
                     moving targets: [(carrier: String, target: LoomKeyframeTarget)] = [], holdsLastFrame: Bool = false, completion: (() -> Void)? = nil) {
        Self.joinRunLoopCommit()
        _ = loomView.handle(event, arguments)
        var pending = completion, last: String?
        if completion != nil { last = LoomSurfaceValues.field(value("moves") ?? .null, "done")?.asString }
        for (carrier, target) in targets {
            let ends = carrier == last
            if loomView.mirrorKeyframes(of: "modal.motion.\(carrier)", onto: target, holdsLastFrame: holdsLastFrame, completesWhenCut: true, completion: ends ? pending : nil), ends { pending = nil }
        }
        for (carrier, ids) in elements {
            for layer in ids.flatMap({ id in loomView.element(id: id)?.appKitLayer.map { [$0] } ?? loomView.attachmentLayers(id: id) }) {
                _ = loomView.mirrorKeyframes(of: "modal.motion.\(carrier)", onto: layer)
            }
        }
        pending?()
        loomView.forgetKeyframeMirrors()
    }

    func fly(_ flying: LoomPlatformLayer, from rect: CGRect, of source: LoomPlatformView, to destination: CGRect) {
        guard let layer else { return }
        let start = layerRect(source.convert(rect, to: view)), end = layerRect(destination)
        guard !start.isEmpty else { return }
        LoomLayerTransaction.begin(animated: false)
        flying.removeFromSuperlayer()
        flying.anchorPoint = .zero
        flying.frame = start
        layer.addSublayer(flying)
        play("fly", LoomDocumentModal.flight(start, end), moving: [("flight", flying)], holdsLastFrame: true)
        LoomLayerTransaction.commit()
    }

    private func makeMedia(_ element: Element) -> LoomNativeControl? {
        let slot = element.style.image
        if slot.hasPrefix("modal:content") { return contentControl }
        return slot == "modal:footerView" ? footerView.map { HostedControl(view: $0) } : nil
    }

    private func layout(_ id: String) -> CGRect? { loomView.pageRect(id, skipHidden: false, layoutOnly: true) }

    private func layoutInContainer(_ id: String) -> CGRect? {
        guard let frame = layout(id) else { return nil }
        let origin = containerFrame.origin
        return frame.offsetBy(dx: -origin.x, dy: -origin.y)
    }

    public var containerElement: Element? { loomView.element(id: "modal.container") }
    public var containerFrame: CGRect { layout("modal.container") ?? .zero }
    public var pageFrame: CGRect { layoutInContainer("modal.page") ?? clipFrame }
    public var clipFrame: CGRect { layoutInContainer("modal.content") ?? containerHost.bounds }

    private func syncContainer() {
        guard !isMorphing else { return }
        if let container = containerElement {
            guard containerHost.element !== container || loomView.presentationRoutes.isEmpty else { return }
            if containerHost.superview == nil { loomView.addSubview(containerHost) }
            loomView.setPresentationHosts([(container, containerHost)])
        } else if !loomView.presentationRoutes.isEmpty {
            loomView.setPresentationHosts([])
            containerHost.removeFromSuperview()
        }
    }
}
