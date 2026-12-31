import Foundation
import LoomCore
#if LOOM_PORTABLE
import LoomNavigation
#else
import AppKit
import LoomCoreAnimationCA
#endif

public final class LoomMagnifyView: LoomPlatformView {
    private let rule: LoomRule
    public private(set) var contentView: LoomPlatformView
    public var onLayout: (() -> Void)?
    public var onRelease: ((LoomPlatformEvent) -> Void)?
    public var onMagnify: ((CGFloat) -> Void)?
    public var onSmartSize: ((CGSize) -> Void)?
    #if LOOM_PORTABLE
    private var glide: LoomFrameMotion? { didSet { oldValue.map(LoomHostMotion.stop); glide.map(LoomHostMotion.play) } }
    #endif

    public var contentSize: CGSize { didSet { ask("resize", [.double(contentSize.width), .double(contentSize.height)]) } }
    public var magnify: CGFloat { number("zoom") }

    public var maxMagnify: CGFloat {
        get { number("most") }
        set { rule.set("most", .double(newValue)) }
    }

    public var minMagnify: CGFloat {
        get { number("least") }
        set { rule.set("least", .double(newValue)) }
    }

    public init(_ contentView: LoomPlatformView, contentSize: CGSize) {
        self.contentView = contentView
        self.contentSize = contentSize
        let size = Value.list([.double(contentSize.width), .double(contentSize.height)])
        rule = LoomRule(document: LoomPlans.magnify, initialState: ["content": size, "toldSize": size], trust: .app)
        contentView.setFrameSize(contentSize)
        super.init(frame: .zero)
        #if !LOOM_PORTABLE
        contentView.wantsLayer = true
        wantsLayer = true
        layer?.backgroundColor = .clear
        contentView.layer?.backgroundColor = .clear
        #endif
        addSubview(contentView)
        rule.onEmit = { [weak self] _, ticket in
            guard let self else { return }
            let plan = self.ask("report", ticket)
            if let zoom = plan["zoom"]?.asDouble { self.onMagnify?(zoom) }
            if let size = plan["size"]?.asList?.compactMap(\.asDouble), size.count == 2 { self.onSmartSize?(CGSize(width: size[0], height: size[1])) }
        }
    }

    #if LOOM_PORTABLE
    required public convenience init(frame: CGRect) {
        self.init(LoomPlatformView(frame: .zero), contentSize: frame.size)
        self.frame = frame
    }
    #else
    required init?(coder: NSCoder) { fatalError() }
    #endif

    private func number(_ name: String) -> CGFloat { rule.value(of: name)?.asDouble ?? 1 }

    private var room: Value {
        #if LOOM_PORTABLE
        let fallback = System.backingScale
        #else
        let fallback = NSScreen.main?.backingScaleFactor ?? 2
        #endif
        return .list([.double(frame.width), .double(frame.height), .double(Double(window?.backingScaleFactor ?? fallback)), .bool(isFlipped)])
    }

    private var body: Value {
        #if LOOM_PORTABLE
        let goal = glide?.target ?? contentView.frame
        #else
        let goal = contentView.frame
        #endif
        return .list([.double(goal.minX), .double(goal.minY), .double(goal.width), .double(goal.height)])
    }

    @discardableResult private func ask(_ question: String, _ arguments: [Value] = []) -> LoomRecord {
        guard case let .record(plan)? = rule.run(question, [room, body] + arguments, reading: "plan") else { preconditionFailure("Missing plan for \(question)") }
        if let target = frame(plan["frame"]) { place(target, animated: plan["animated"] == .bool(true)) }
        return plan
    }

    @discardableResult private func ask(_ question: String, _ arguments: [Value] = [], at point: CGPoint) -> LoomRecord {
        ask(question, arguments + [.double(point.x), .double(point.y)])
    }

    private func frame(_ value: Value?) -> CGRect? {
        guard let sides = value?.asList?.compactMap(\.asFiniteDouble), sides.count == 4 else { return nil }
        return CGRect(x: sides[0], y: sides[1], width: sides[2], height: sides[3])
    }

    private func point(_ event: LoomInputEvent) -> CGPoint { convert(event.locationInWindow, from: nil) }

    private func place(_ target: CGRect, animated: Bool) {
        #if LOOM_PORTABLE
        glide = nil
        if animated {
            glide = LoomFrameMotion(contentView, from: contentView.frame, to: target, curve: LoomCurve(kind: .timing("easeInEaseOut"), duration: 0.25, delay: 0)) { [weak self] shown, _, ended in
                self?.contentView.frame = shown
                if ended { self?.glide = nil }
            }
            return
        }
        #else
        if animated { return contentView.animator().frame = target }
        #endif
        if contentView.frame != target { contentView.frame = target }
    }

    public var contentFrame: CGRect { frame(ask("fitted")["fitted"]) ?? contentView.frame }

    public var mouseInContent: Bool {
        guard let window else { return false }
        return contentView.frame.contains(convert(window.mouseLocationOutsideOfEventStream, from: nil))
    }

    public func swapView(_ newView: LoomPlatformView) {
        contentView.removeFromSuperview()
        newView.removeFromSuperview()
        contentView = newView
        addSubview(newView)
        resetMagnify()
    }

    public func resetMagnify() { ask("reset") }
    public func zoomIn() { ask("step", [.double(0.5)]) }
    public func zoomOut() { ask("step", [.double(-0.5)]) }
    public func addSmart(for location: CGPoint) { ask("smart", [.bool(false)], at: location) }
    public func add(magnify delta: CGFloat, for location: CGPoint, animated: Bool = false) { ask("add", [.double(delta), .bool(animated)], at: location) }
    public func updateLayout(size: CGSize, animated: Bool) { ask("layout", [.double(size.width), .double(size.height), .bool(animated)]) }

    private func finishLayout() {
        updateLayout(size: frame.size, animated: false)
        onLayout?()
    }

    public override func magnify(with event: LoomPlatformEvent) {
        let phase = event.eventPhase == .began ? "began" : event.eventPhase == .ended || event.eventPhase == .cancelled ? "ended" : ""
        ask("pinch", [.double(event.magnification), .string(phase)], at: point(event))
    }

    public override func mouseDragged(with event: LoomPlatformEvent) {
        super.mouseDragged(with: event)
        ask("drag", at: point(event))
    }

    public override func mouseUp(with event: LoomPlatformEvent) {
        ask("release")
        if let onRelease { onRelease(event) } else { super.mouseUp(with: event) }
    }

    public override func scrollWheel(with event: LoomPlatformEvent) {
        let isPinch = event.eventKind == .magnify || event.eventKind == .smartMagnify
        if isPinch ? magnify == minMagnify : passes(event, offered: false) { super.scrollWheel(with: event) }
    }

    private func passes(_ event: LoomInputEvent, offered: Bool) -> Bool {
        ask("wheel", [.double(event.scrollingDeltaX), .double(event.scrollingDeltaY), .bool(event.eventKind == .scroll && event.eventModifiers.contains(.command)),
                      .bool(!event.eventMomentum.isEmpty), .bool(event.isDirectionInvertedFromDevice), .bool(event.hasPreciseScrollingDeltas), .bool(offered)],
            at: point(event))["passes"] == .bool(true)
    }

    public override func viewWillMove(toWindow newWindow: LoomPlatformWindow?) {
        super.viewWillMove(toWindow: newWindow)
        guard newWindow == nil else { return }
        #if LOOM_PORTABLE
        glide = nil
        #endif
        ask("leave")
    }

    #if LOOM_PORTABLE
    public override func frameSizeDidChange(from previous: CGSize) {
        super.frameSizeDidChange(from: previous)
        finishLayout()
    }

    package func takesNotch(_ event: LoomInputEvent) -> Bool { !passes(event, offered: true) }

    func takesPointer(_ event: LoomInputEvent) -> Bool {
        switch event.eventKind {
        case .primaryDown: ask("press", at: point(event))
        case .primaryDragged: mouseDragged(with: event)
        case .primaryUp: mouseUp(with: event)
        case .magnify: magnify(with: event)
        case .smartMagnify: ask("smart", [.bool(true)], at: point(event))
        case .scroll: scrollWheel(with: event)
        default: return false
        }
        return true
    }
    #else
    public override func resizeSubviews(withOldSize oldSize: CGSize) {
        super.resizeSubviews(withOldSize: oldSize)
        updateLayout(size: frame.size, animated: false)
    }

    public override func layout() {
        super.layout()
        finishLayout()
    }

    public override func smartMagnify(with event: NSEvent) { ask("smart", [.bool(true)], at: point(event)) }
    public override func mouseDown(with event: NSEvent) { ask("press", at: point(event)) }
    #endif
}

#if LOOM_PORTABLE
final class LoomFrameMotion: LoomHostMotionPlayer {
    let target: CGRect, offset: CGFloat
    var movesIn: LoomHostWindow? { view?.window }
    private weak var view: LoomHostView?
    private let start: CGRect
    private let begin = LoomHostMotion.now()
    private let curve: LoomCurve
    private let show: (CGRect, CGFloat, Bool) -> Void

    init(_ view: LoomHostView, from start: CGRect, to target: CGRect, offset: CGFloat = 0, curve: LoomCurve, _ show: @escaping (CGRect, CGFloat, Bool) -> Void) { (self.view, self.start, self.target, self.offset, self.curve, self.show) = (view, start, target, offset, curve, show) }

    func advance(to time: TimeInterval) -> Bool {
        let part = min(1, max(0, (time - begin) / curve.duration)), along = CGFloat(curve.progress(at: part * curve.duration))
        func mix(_ from: CGFloat, _ to: CGFloat) -> CGFloat { from + (to - from) * along }
        show(part < 1 ? CGRect(x: mix(start.minX, target.minX), y: mix(start.minY, target.minY), width: mix(start.width, target.width), height: mix(start.height, target.height)) : target, along, part >= 1)
        return part < 1
    }
}
#endif
