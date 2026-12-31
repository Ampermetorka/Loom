import AppKit
import LoomCore
import LoomCoreAnimation
import LoomGeometry
@_exported import QuartzCore

extension NSResponder: LoomFocusTarget {}
extension NSView: LoomHost {
    public var childHosts: [LoomHost] { subviews }
}
extension NSView: LoomKeyframeTarget {
    public func applyKeyframes(_ k: LoomKeyframes, _ options: LoomKeyframeMirrorOptions, completion: (() -> Void)?) {
        if layer == nil { wantsLayer = true }
        guard let layer else { return }
        LoomKeyframeMirroring.apply(k, to: layer, flippedParent: superview?.isFlipped ?? false, flipped: isFlipped, options, completion: completion)
    }

    public func removeKeyframes() {
        if let layer { LoomKeyframeMirroring.remove(from: layer) }
    }
}
extension NSView: LoomFocusHost {}
extension NSWindow: LoomHostWindow {
    public var focusTarget: LoomFocusTarget? { firstResponder }
}
extension NSView: LoomFollowingView {}
package extension LoomHostWindow {
    var focusedHost: LoomFocusHost? {
        if let editor = focusTarget as? NSTextView, editor.isFieldEditor { return editor.delegate as? NSView }
        return focusTarget as? NSView
    }

    func focus(_ target: LoomFocusTarget) -> Bool { (self as? NSWindow)?.makeFirstResponder(target as? NSResponder) ?? false }
}
extension CALayer: LoomHostLayer {}
extension CATransaction: LoomTransactionHost {}
public typealias LoomLayerTransaction = LoomLayerTransactions<CATransaction>

package final class LoomNativeContainerView: NSView {
    let content: NSView?
    var resized: ((CGSize) -> Void)?
    var moved: ((Bool) -> Void)?
    package fileprivate(set) weak var surface: LoomPresentationSlot?
    private var mounted: LoomPresentationSlot?

    package override func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        mounted = LoomSlotMount.kept(inParent: superview != nil, surface, retained: surface?.retainWhilePresented == true)
    }

    package override func mouseMoved(with event: NSEvent) {
        if let surface { surface.moved?(event) } else { super.mouseMoved(with: event) }
    }

    package override func mouseEntered(with event: NSEvent) {
        if let surface { surface.moved?(event) } else { super.mouseEntered(with: event) }
    }

    package override func mouseExited(with event: NSEvent) {
        if let surface { surface.exited?(event) } else { super.mouseExited(with: event) }
    }

    package override func cursorUpdate(with event: NSEvent) {
        if let cursor = surface?.cursor { cursor() } else { super.cursorUpdate(with: event) }
    }

    package override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        mounted = LoomSlotMount.kept(mounted, inWindow: window != nil, surface, retained: surface?.retainWhilePresented == true)
        moved?(true)
    }
    package override func setFrameOrigin(_ point: NSPoint) {
        let changed = point != frame.origin
        super.setFrameOrigin(point)
        if changed { moved?(false) }
    }
    var passThroughBackground = false
    var ignoreHits = false
    let takesHits: Bool
    var usesFlippedCoordinates = true
    var accepts: ((CGPoint) -> Bool)?
    var press: ((NSEvent) -> Void)?
    var zoom: ((NSEvent) -> Bool)?
    package override func mouseDown(with event: NSEvent) {
        if let press { press(event) } else { super.mouseDown(with: event) }
    }
    package override func mouseUp(with event: NSEvent) {
        if let release = surface?.release { release(event) } else { super.mouseUp(with: event) }
    }
    package override func scrollWheel(with event: NSEvent) {
        if surface?.blocksScroll != true { super.scrollWheel(with: event) }
    }
    package override func magnify(with event: NSEvent) {
        if zoom?(event) != true { super.magnify(with: event) }
    }
    private var mirror = LoomSlotMirror.none

    init(_ content: NSView?, takesHits: Bool) {
        self.content = content
        self.takesHits = takesHits
        super.init(frame: content?.frame ?? .zero)
        wantsLayer = true
        layer?.masksToBounds = true
        if let content {
            content.frame = bounds
            addSubview(content)
        }
    }

    package required init?(coder: NSCoder) { fatalError() }

    package override var isFlipped: Bool { usesFlippedCoordinates }
    package override var wantsUpdateLayer: Bool { true }
    package override func hitTest(_ point: NSPoint) -> NSView? {
        LoomSlotHit<NSView>(ignored: ignoreHits || surface?.passive == true, takesHits: takesHits, passesBackground: passThroughBackground, accepts: accepts, route: surface?.route)
            .target(in: self, at: point) { super.hitTest($0) }
    }

    package override func setFrameSize(_ newSize: NSSize) {
        let previous = frame.size
        super.setFrameSize(newSize)
        if previous != newSize { surface?.resize(from: previous) }
        resized?(newSize)
        if let content, content.frame != bounds { content.frame = bounds }
        applyMirror()
    }

    package override func updateLayer() {
        super.updateLayer()
        applyMirror()
    }

    package func setMirror(_ value: CGPoint) {
        let value = LoomSlotMirror(x: value.x, y: value.y)
        guard value != mirror else { return }
        mirror = value
        applyMirror()
    }

    private func applyMirror() {
        guard let layer else { return }
        let transform = CATransform3D(mirror.transform(size: bounds.size, anchor: layer.anchorPoint))
        guard !CATransform3DEqualToTransform(layer.sublayerTransform, transform) else { return }
        LoomLayerTransaction.begin(animated: false)
        layer.sublayerTransform = transform
        LoomLayerTransaction.commit()
    }
}

public protocol LoomStageDropTarget: AnyObject {
    func enter(_ sender: NSDraggingInfo)
    func updateDrop(at location: NSPoint)
    func performDrop(at location: NSPoint) -> Bool
    func endDrop()
}

open class LoomStageView: NSView {
    public weak var dropTarget: LoomStageDropTarget?

    public override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.masksToBounds = true
        autoresizesSubviews = false
    }

    public required init?(coder: NSCoder) { nil }

    public override var isFlipped: Bool { true }
    public override var wantsDefaultClipping: Bool { false }
    public override func acceptsFirstMouse(for event: NSEvent?) -> Bool { dropTarget != nil || super.acceptsFirstMouse(for: event) }

    public override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard let dropTarget else { return [] }
        dropTarget.enter(sender)
        return .copy
    }

    public override func draggingUpdated(_ sender: NSDraggingInfo) -> NSDragOperation {
        guard let dropTarget else { return [] }
        dropTarget.updateDrop(at: sender.draggingLocation)
        return .copy
    }

    public override func performDragOperation(_ sender: NSDraggingInfo) -> Bool { dropTarget?.performDrop(at: sender.draggingLocation) ?? false }
    public override func draggingExited(_ sender: NSDraggingInfo?) { dropTarget?.endDrop() }
    public override func draggingEnded(_ sender: NSDraggingInfo?) { dropTarget?.endDrop() }
}

open class LoomLayerSlot {
    package let slotView: LoomNativeContainerView
    public var view: NSView { slotView }
    package var passThroughBackground: Bool {
        get { slotView.passThroughBackground }
        set { slotView.passThroughBackground = newValue }
    }
    package var ignoreHits: Bool {
        get { slotView.ignoreHits }
        set { slotView.ignoreHits = newValue }
    }

    public func interaction(accepts: @escaping (CGPoint) -> Bool, press: @escaping (NSEvent) -> Void, zoom: @escaping (NSEvent) -> Bool) {
        slotView.accepts = accepts
        slotView.press = press
        slotView.zoom = zoom
    }

    public var onResize: ((CGSize) -> Void)? {
        get { slotView.resized }
        set { slotView.resized = newValue }
    }
    public var onMove: ((Bool) -> Void)? {
        get { slotView.moved }
        set { slotView.moved = newValue }
    }

    public init(content: NSView? = nil, flipped: Bool = true, interactive: Bool = false) {
        slotView = LoomNativeContainerView(content, takesHits: interactive)
        slotView.usesFlippedCoordinates = flipped
    }
}

open class LoomPresentationSlot: LoomLayerSlot {
    open var retainWhilePresented: Bool { false }
    open var passive: Bool { false }
    open var blocksScroll: Bool { false }
    public var moved: ((NSEvent) -> Void)?
    public var exited: ((NSEvent) -> Void)?
    public var cursor: (() -> Void)?
    public var release: ((NSEvent) -> Void)?
    public var press: ((NSEvent) -> Void)? {
        get { slotView.press }
        set { slotView.press = newValue }
    }
    public var frame: CGRect {
        get { view.frame }
        set { view.frame = newValue }
    }
    public var bounds: CGRect { view.bounds }
    public var layer: CALayer? { view.layer }
    public var window: NSWindow? { view.window }

    public init(frame: CGRect) {
        super.init(interactive: true)
        view.frame = frame
        view.setAccessibilityElement(false)
        slotView.surface = self
    }

    open func resize(from previous: CGSize) {}
    public var route: ((NSView, CGPoint) -> NSView?)?
}

public enum LoomMainScreen {
    public static var scale: CGFloat? { NSScreen.main?.backingScaleFactor }
}

public enum LoomMotionPreferences {
    public static var reduceMotion: Bool {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    }
}

public extension LoomHost {
    var appKitView: NSView? { self as? NSView }

    func move(to frame: CGRect, duration: TimeInterval, timing: CAMediaTimingFunction, completion: (() -> Void)? = nil) {
        guard duration > 0, let view = appKitView else {
            self.frame = frame
            completion?()
            return
        }
        NSAnimationContext.runAnimationGroup({ context in
            context.duration = duration
            context.timingFunction = timing
            view.animator().frame = frame
        }, completionHandler: completion)
    }

    func postLayoutChange(focusing element: Any? = nil) {
        guard let element else { return NSAccessibility.post(element: self, notification: .layoutChanged) }
        NSAccessibility.post(element: self, notification: .layoutChanged, userInfo: [.uiElements: [element]])
    }

    var displayScopeAnchor: AnyObject? {
        guard let view = appKitView, let window = view.window else { return nil }
        var anchor: AnyObject = window
        var current: NSView? = view
        while let candidate = current {
            if candidate is NSScrollView {
                anchor = candidate
            }
            current = candidate.superview
        }
        return anchor
    }
}

package enum LoomLayerHost {
    package static func make(frame: CGRect) -> (view: LoomHost, layer: CALayer)? {
        let view = NSView(frame: frame)
        view.wantsLayer = true
        return view.layer.map { (view, $0) }
    }
}

package extension LoomHost {
    var parentHost: LoomHost? { appKitView?.superview }
    var visibleBounds: CGRect { appKitView?.visibleRect ?? .null }

    func addHost(_ host: LoomHost) {
        if let view = host.appKitView { appKitView?.addSubview(view) }
    }

    func layoutNow() { appKitView?.layoutSubtreeIfNeeded() }

    func pinSize() -> () -> Void {
        guard let view = appKitView else { return {} }
        let mask = view.autoresizingMask
        view.autoresizingMask = []
        return { view.autoresizingMask = mask }
    }

    func rect(_ rect: CGRect, from host: LoomHost) -> CGRect { appKitView?.convert(rect, from: host.appKitView) ?? rect }
    func point(_ point: CGPoint, from host: LoomHost) -> CGPoint { appKitView?.convert(point, from: host.appKitView) ?? point }
}

public extension LoomInputEvent {
    var appKitEvent: NSEvent? { self as? NSEvent }
}

package extension LoomAccessibilityAction {
    var appKitAction: NSAccessibilityCustomAction { NSAccessibilityCustomAction(name: name, handler: handler) }
}

package extension NSView {
    func embeddedInHost(drawsOutsideFrame: Bool) -> LoomHost {
        let host = NSView()
        frame = host.bounds
        autoresizingMask = [.width, .height]
        host.addSubview(self)
        if drawsOutsideFrame, #available(macOS 14.0, *) {
            host.clipsToBounds = false
            clipsToBounds = false
        }
        return host
    }
}

public extension LoomHostLayer {
    var appKitLayer: CALayer? { self as? CALayer }
    var owningHost: LoomHost? { appKitLayer.flatMap { sequence(first: $0, next: \.superlayer).lazy.compactMap { $0.delegate as? NSView }.first } }
}

public extension Element {
    var appKitLayer: CALayer? { renderObject as? CALayer }
}

public extension NSWindow {
    @_disfavoredOverload @discardableResult
    func makeFirstResponder(_ target: LoomFocusTarget?) -> Bool { makeFirstResponder(target as? NSResponder) }
}

public enum LoomApplicationFocus {
    public static let gained = [NSApplication.didBecomeActiveNotification, NSWindow.didBecomeKeyNotification]
    public static let lost = [NSApplication.didResignActiveNotification, NSWindow.didResignKeyNotification]
    public static let activityChanges = [NSApplication.didBecomeActiveNotification, NSApplication.didResignActiveNotification]
    public static var isActive: Bool { NSApp?.isActive == true }
}

extension CGContext {
    package func configureGlyphs(smooth: Bool) {
        setAllowsAntialiasing(true)
        setShouldAntialias(true)
        setAllowsFontSubpixelPositioning(true)
        setShouldSubpixelPositionFonts(true)
        setAllowsFontSmoothing(smooth)
        setShouldSmoothFonts(smooth)
    }
}

package final class LoomSingleLineEditor {
    package init() {}

    package var onBecome: (() -> Void)?
    package var onResign: (() -> Void)?
    package var onBackingChange: (() -> Void)?
    package var onWindowWillChange: ((NSWindow?) -> Void)?
    private var attachment: NSKeyValueObservation?
    private var focus: NSKeyValueObservation?
    private var scale: NSKeyValueObservation?
    private var active = false

    package func bind(_ input: NSTextView) {
        attachment = input.observe(\.window, options: [.initial, .old]) { [weak self] editor, change in
            guard let self else { return }
            if let old = change.oldValue ?? nil, old !== editor.window { onWindowWillChange?(editor.window) }
            focus = editor.window?.observe(\.firstResponder, options: [.initial]) { [weak self, weak editor] window, _ in
                self?.setActive(window.firstResponder === editor)
            }
            scale = editor.window?.observe(\.backingScaleFactor, options: [.initial]) { [weak self] _, _ in self?.onBackingChange?() }
            if editor.window == nil { setActive(false) }
        }
    }

    private func setActive(_ value: Bool) {
        guard value != active else { return }
        active = value
        if value { onBecome?() } else { onResign?() }
    }

    package static func normalize(_ input: NSTextView) {
        guard !input.hasMarkedText(), let line = LoomSingleLineText(input.string, selection: input.selectedRange()) else { return }
        input.string = line.text
        input.setSelectedRange(line.selection)
    }

    package static func make() -> NSTextView {
        let input: NSTextView
        if #available(macOS 13.0, *) {
            input = NSTextView(usingTextLayoutManager: false)
        } else {
            input = NSTextView(frame: .zero)
        }
        input.focusRingType = .none
        input.backgroundColor = .clear
        input.drawsBackground = false
        input.isRichText = false
        input.allowsUndo = false
        input.isAutomaticTextCompletionEnabled = false
        input.isContinuousSpellCheckingEnabled = false
        input.isGrammarCheckingEnabled = false
        input.isAutomaticSpellingCorrectionEnabled = false
        input.isAutomaticTextReplacementEnabled = false
        input.isAutomaticQuoteSubstitutionEnabled = false
        input.isAutomaticDashSubstitutionEnabled = false
        if #available(macOS 14.0, *) {
            input.inlinePredictionType = .no
        }
        if #available(macOS 15.0, *) {
            input.writingToolsBehavior = .none
        }
        input.textContainer?.maximumNumberOfLines = 1
        input.textContainer?.widthTracksTextView = true
        input.textContainer?.heightTracksTextView = false
        input.isHorizontallyResizable = false
        input.isVerticallyResizable = false
        return input
    }
}
