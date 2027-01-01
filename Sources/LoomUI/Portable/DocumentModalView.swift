import Foundation
import LoomApp; import LoomCore
import LoomNavigation

public final class LoomDocumentModalView: LoomDocumentModalBase {
    public final class HostedControl: LoomNativeControl {
        public let view: LoomPlatformView
        public var mountHost: LoomHost { view }

        public init(view: LoomPlatformView) {
            self.view = view
        }

        public func update(_ element: Element, theme: LoomTheme, animated: Bool) {}
    }

    private(set) lazy var chrome = ModalFrame(loomView, in: view)
    public let loomView: LoomView
    public var containerHost: LoomPresentationHost { chrome.box }
    public let contentView: LoomPlatformView
    let contentControl: LoomViewSlot
    public var redirectsMouse = false
    var isPassivePreview = false
    public var isMorphing: Bool { get { chrome.isMorphing } set { chrome.isMorphing = newValue } }
    public var onEvent: ((String, [Value]) -> Void)?
    public var onParentResize: ((CGSize) -> Void)?
    public var footerView: LoomPlatformView?
    private let context: LoomUIContext

    public init(frame: CGRect, chrome: LoomDocumentModal.Chrome) {
        let contentView = Self.makeContentView()
        self.contentView = contentView
        contentControl = LoomViewSlot(contentView)
        footerView = chrome.footerView
        var context = chrome.context
        context.theme.images = { [images = chrome.images, base = context.theme.images] in images[$0] ?? base?($0) }
        self.context = context
        loomView = LoomView(document: chrome.document, context: context, initialState: chrome.state, frame: CGRect(origin: .zero, size: frame.size), trust: .app, rendersInitially: false)
        super.init(frame: frame)
        configureChrome()
        loomView.media = { [weak self] element, _ in self?.makeMedia(element) }
        loomView.onEmit = { [weak self] event, args in self?.onEvent?(event, args) }
        view.addSubview(loomView)
        self.chrome.open()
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

    func passesThrough(hit: LoomPlatformView?) -> Bool { redirectsMouse && (hit === view || hit === loomView) }

    private func parentDidResize() {
        let newSize = bounds.size
        ModalFrame.joinRunLoopCommit()
        chrome.resize(to: newSize)
        loomView.frame = bounds
        loomView.updateNow()
        onParentResize?(newSize)
    }

    public func set(_ values: [String: Value], animation: (duration: Double, curve: LoomCurve?)? = nil) { chrome.set(values, animation: animation) }
    public func value(_ key: String) -> Value? { chrome.value(key) }

    public func refreshContent() {
        prepareContentRefresh()
        if let element = loomView.element(id: "modal.content") { contentControl.applySlot(element) }
    }

    public func reload(_ document: Document) {
        ModalFrame.joinRunLoopCommit()
        loomView.reload(context: context, document: document)
        refreshContent()
    }

    public func play(_ event: String, _ arguments: [Value], onto elements: [String: [String]] = [:],
                     moving targets: [(carrier: String, target: LoomKeyframeTarget)] = [], holdsLastFrame: Bool = false, completion: (() -> Void)? = nil) {
        chrome.play(event, arguments, onto: elements, moving: targets, holdsLastFrame: holdsLastFrame, completion: completion)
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

    public var containerElement: Element? { loomView.element(id: "modal.container") }
    public var containerFrame: CGRect { chrome.boxFrame }
    public var pageFrame: CGRect { chrome.pageFrame }
    public var clipFrame: CGRect { chrome.clipFrame }
}
