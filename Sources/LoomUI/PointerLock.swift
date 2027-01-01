import Foundation
import LoomCore

final class LoomPointerLock {
    let id: UInt64
    weak var element: Element?
    weak var window: LoomHostWindow?
    let point: CGPoint
    var monitors: [LoomEventMonitor] = []
    var stopFrames: (() -> Void)?
    private let capture: LoomPointerCapture
    private var captured = true

    init(element: Element, point: CGPoint, window: LoomHostWindow, capture: LoomPointerCapture, page: UInt64 = 0) {
        self.element = element
        self.point = point
        self.window = window
        self.capture = capture
        capture.lock()
        id = LoomPointerLockBridge.begin(page: page, window: 0, at: point, time: 0, scale: 1, system: false, locked: true)?.id ?? 0
    }

    func end() -> [Value]? {
        guard captured else { return nil }
        captured = false
        let look = id == 0 ? nil : LoomPointerLockBridge.release(id: id, external: (0, 0, true)).look
        Self.release(monitors, stopFrames, capture)
        monitors = []
        stopFrames = nil
        return look
    }

    func finish() {
        guard captured else { return }
        captured = false
        Self.release(monitors, stopFrames, capture)
        monitors = []
        stopFrames = nil
    }

    private static func release(_ monitors: [LoomEventMonitor], _ stopFrames: (() -> Void)?, _ capture: LoomPointerCapture) {
        monitors.forEach { $0.cancel() }
        stopFrames?()
        capture.unlock()
    }

    deinit {
        guard captured else { return }
        if Thread.isMainThread { _ = end(); return }
        DispatchQueue.main.async { [id, monitors, stopFrames, capture] in
            if id != 0 { _ = LoomPointerLockBridge.release(id: id, external: (0, 0, true)) }
            Self.release(monitors, stopFrames, capture)
        }
    }
}

extension LoomView {
    @_spi(LoomTools) public static var pointerCapture = LoomPointerCapture.system
    private static weak var pointerLockOwner: LoomView?

    public var pointerLocked: Bool { pointerLockState != nil }

    public static func releaseActivePointerLock() {
        pointerLockOwner?.releasePointerLock()
    }

    public func showInputCaptureHint() {
        guard LoomCaptureHintPlan.canShow(text: inputCaptureHint, width: bounds.width), let text = inputCaptureHint, window != nil, let root = layer else { return }
        let pill = captureHintPill ?? LoomCaptureHintPill()
        captureHintPill = pill
        let ink = theme.color(nil, default: "background"), fill = theme.color(nil, default: "text")
        let caption = LoomCoreTextBackend.Label(text, font: LoomFont.systemFont(ofSize: 12, weight: .medium), color: ink)
        let plan = LoomCaptureHintPlan(text: caption.size, width: bounds.width, top: max(0, visibleRect.minY))
        pill.show(text, ink: ink, frame: plan.frame, label: plan.label, in: root, placedIn: content,
                  scale: window?.backingScaleFactor ?? 2, fill: fill.copy(alpha: 0.86) ?? fill) { context in
            _ = LoomHostInk.drawing(in: context, flipped: false) { caption.draw(at: .zero) }
        }
    }

    public var inputCaptureHintShown: Bool { captureHintPill?.isShown == true }

    public func hideInputCaptureHint() {
        captureHintPill?.hide()
    }

    func pointerLockMouseDown(_ event: LoomInputEvent, at p: CGPoint) {
        guard let window,
              LoomPointerLockBridge.canBegin(
                lookHandlers: runtime.lookHandlers,
                alreadyLocked: pointerLockState != nil,
                kind: event.eventKind,
                screenHint: inputCaptureHint,
                fallbackHint: nil,
                hasDisallowedModifier: !event.eventModifiers.isDisjoint(with: [.control, .command, .option]),
                sameWindow: event.eventWindow === window,
                isKeyWindow: window.isKeyWindow,
                appActive: LoomPlatformView.appIsActive(),
                hasModal: LoomPlatformView.input.hasModal(over: window),
                playbackActive: playbackActive,
                visible: !isHiddenOrHasHiddenAncestor,
                containsPoint: visibleRect.contains(p)
              ),
              let e = lookTarget(at: p) else { return }
        if window.firstResponder !== self, acceptsFocus { window.makeFirstResponder(self) }
        guard window.firstResponder === self else { return }
        beginPointerLock(e, at: p, in: window)
    }

    private func beginPointerLock(_ e: Element, at p: CGPoint, in window: LoomHostWindow) {
        LoomView.pointerLockOwner?.releasePointerLock()
        let lock = LoomPointerLock(element: e, point: p, window: window, capture: LoomView.pointerCapture, page: runtime.handle?.id ?? 0)
        pointerLockState = lock
        LoomView.pointerLockOwner = self
        lock.monitors = [LoomPlatformView.input.capturePointer(in: window) { [weak self] in self?.releasePointerLock() },
                         LoomPlatformView.input.monitor([.keyDown, .primaryDown, .secondaryDown]) { [weak self] event in
                             self?.pointerLockMonitor(event)
                             return false
                         }]
        lock.stopFrames = loomFrames(maxFps: 0) { [weak self] _ in self?.flushPointerLook() }
        deliverLook(e, [.double(0), .double(0), .bool(true)])
        showInputCaptureHint()
    }

    public func releasePointerLock() {
        guard let lock = pointerLockState else { return }
        pointerLockState = nil
        if LoomView.pointerLockOwner === self { LoomView.pointerLockOwner = nil }
        let look = lock.end()
        if let e = lock.element, e.style.onLook != nil, isAttached(e), let look {
            deliverLook(e, look)
        }
    }

    func pointerLockMonitor(_ event: LoomInputEvent) {
        guard pointerLockState != nil else { return }
        if LoomPointerLockBridge.shouldReleaseOnMonitor(
            kind: event.eventKind,
            keyCode: event.keyCode,
            hasCommand: event.eventModifiers.contains(.command),
            hasControl: event.eventModifiers.contains(.control),
            sameWindow: event.eventWindow === window
        ) {
            releasePointerLock()
        }
    }

    func validLookElement() -> Element? {
        guard let lock = pointerLockState, let e = lock.element, e.style.onLook != nil, !e.style.disabled, !e.style.hidden, isAttached(e),
              let window, window === lock.window, window.isKeyWindow, window.firstResponder === self,
              playbackActive, !isHiddenOrHasHiddenAncestor, visibleRect.contains(lock.point) else { return nil }
        return e
    }

    public func routeCapturedPointer(_ event: LoomInputEvent) -> Bool {
        guard let lock = pointerLockState else { return false }
        switch LoomPointerLockBridge.capturedPointerAction(kind: event.eventKind, hasValidTarget: validLookElement() != nil) {
        case 2:
            _ = LoomPointerLockBridge.route(id: lock.id, window: 0, phase: 0, secondary: false, hasControl: false, sameWindow: true, at: .zero, external: (Double(event.deltaX), Double(event.deltaY), true))
            return true
        case 1:
            releasePointerLock()
            return false
        case 3:
            deliverCapturedGesture(event)
            return true
        default:
            return false
        }
    }

    @_spi(LoomTools) public func flushPointerLook() {
        guard let lock = pointerLockState else { return }
        let e = validLookElement()
        let out = LoomPointerLockBridge.frame(id: lock.id, window: 0, scale: 1, valid: e != nil, external: (0, 0, true))
        if out.ended {
            pointerLockState = nil
            if LoomView.pointerLockOwner === self { LoomView.pointerLockOwner = nil }
            lock.finish()
            if let e = lock.element, e.style.onLook != nil, isAttached(e), let look = out.look { deliverLook(e, look) }
            return
        }
        if let e, let look = out.look { deliverLook(e, look) }
    }

    private func deliverLook(_ e: Element, _ arguments: [Value]) {
        guard let action = e.style.onLook else { return }
        renderer.tracking = true
        runtime.perform(action: action, on: e, arguments: arguments)
        updateNow()
        renderer.tracking = false
    }

    public func capturesGesture(_ event: LoomInputEvent) -> Bool {
        if pointerLockState != nil { return true }
        return capturesGesture(event.eventKind, at: convert(event.locationInWindow, from: nil))
    }

    func capturesGesture(_ type: LoomEventKind, at p: CGPoint) -> Bool {
        guard visibleRect.contains(p) else { return false }
        return LoomPointerLockBridge.gestureCaptureAction(
            kind: type,
            containsPoint: true,
            hasScrollHandlers: hearsScrolls,
            hasScrollAtPoint: scrollHandler(at: p) != nil,
            hasSwipeAtPoint: swipeTarget(at: p) != nil,
            hasPinchHandlers: hearsPinches,
            hasMagnifyAtPoint: type == .magnify && pinchTarget(.magnify, at: p) != nil,
            hasRotateAtPoint: type == .rotate && pinchTarget(.rotate, at: p) != nil
        ) != 0
    }

    public func deliverCapturedGesture(_ event: LoomInputEvent) {
        let point = pointerLockState?.point ?? convert(event.locationInWindow, from: nil)
        switch LoomPointerLockBridge.gestureCaptureAction(
            kind: event.eventKind,
            containsPoint: true,
            hasScrollHandlers: hearsScrolls,
            hasScrollAtPoint: true,
            hasSwipeAtPoint: true,
            hasPinchHandlers: true,
            hasMagnifyAtPoint: true,
            hasRotateAtPoint: true
        ) {
        case 1:
            if !gestureScroll(event, at: point) { _ = swipeScrollWheel(event, at: point) }
        case 2:
            _ = swipeScrollWheel(event, at: point)
        case 3:
            _ = gestureMagnify(event, at: point)
        case 4:
            _ = gestureRotate(event, at: point)
        default:
            break
        }
    }
}
