import Foundation
import LoomCore

public struct PointerCapture {
    public static let system = PointerCapture()
    var isSystem = true
    var lock: () -> Bool = { false }
    var isLocked: () -> Bool = { false }
    var move: () -> CGSize = { .zero }
    var unlock: () -> Void = {}

    init() {}
    init(lock: @escaping () -> Bool, isLocked: @escaping () -> Bool, move: @escaping () -> CGSize, unlock: @escaping () -> Void) {
        (isSystem, self.lock, self.isLocked, self.move, self.unlock) = (false, lock, isLocked, move, unlock)
    }
}

public final class PointerLock {
    static var capture = RenderWindows.current.pointer
    static var hint: String? = "Press Esc to exit"
    public private(set) static var current: PointerLock?

    public static var active: PointerLock? {
        guard let look = current, look.window === RenderWindows.current else { return nil }
        if look.isValid { return look }
        look.release()
        return nil
    }

    private let id: UInt64
    private let window = RenderWindows.current
    private let windowTag: UInt64
    private weak var screen: Screen?
    private weak var root: Screen?
    private weak var element: Element?
    private let place: CGPoint

    private init(_ id: UInt64, _ element: Element, on screen: Screen, at place: CGPoint) {
        (self.id, self.element, self.screen, self.place) = (id, element, screen, place)
        windowTag = UInt64(window.id) + 1
        root = Array(sequence(first: screen, next: \.parent)).last
    }

    static func begin(_ element: Element, on screen: Screen, at place: CGPoint, time: Double) -> Bool {
        let system = capture.isSystem
        if !system, !capture.lock() { return false }
        let page = screen.runtime.handle?.id ?? 0
        guard let started = LoomPointerLockBridge.begin(page: page, window: UInt64(RenderWindows.current.id) + 1, at: place, time: time, scale: Double(screen.painter.scale), system: system, locked: true) else {
            if !system { capture.unlock() }
            return false
        }
        let look = PointerLock(started.id, element, on: screen, at: place)
        current = look
        look.report(started.look)
        return true
    }

    private var target: (Screen, Element)? {
        guard let screen, let element, element.style.onLook != nil, screen.shows(element) else { return nil }
        return (screen, element)
    }

    private var isValid: Bool {
        let locked = Self.capture.isSystem ? LoomPointerLockBridge.isLocked(id: id, window: windowTag) : Self.capture.isLocked()
        guard locked, let root, RenderWindows.current.screen === root, !root.showsMenu, !root.editing, let element = target?.1 else { return false }
        return !element.style.disabled
    }

    private func pollExternal() -> (dx: Double, dy: Double, locked: Bool)? {
        guard !Self.capture.isSystem else { return nil }
        let move = Self.capture.isLocked() ? Self.capture.move() : .zero
        return (Double(move.width), Double(move.height), Self.capture.isLocked())
    }

    private func report(_ arguments: [Value]?) {
        guard let arguments, let (screen, element) = target else { return }
        screen.look(element, arguments)
    }

    private func finish(_ look: [Value]?, unlock: Bool) {
        if Self.current === self { Self.current = nil }
        if unlock { Self.capture.unlock() }
        report(look)
        requestHostFrame(181)
    }

    func release() {
        guard Self.current === self else { return }
        Self.current = nil
        let out = LoomPointerLockBridge.release(id: id, external: pollExternal())
        finish(out.look, unlock: out.unlock)
    }

    public static func frame(scale: Double) {
        guard let look = active else { return }
        let out = LoomPointerLockBridge.frame(id: look.id, window: look.windowTag, scale: scale, valid: true, external: look.pollExternal())
        if out.ended { return look.finish(out.look, unlock: out.unlock) }
        look.report(out.look)
    }

    public func route(_ kind: UInt32, _ p: CGPoint, button: UInt32) -> CGPoint? {
        guard kind <= 2 else { return nil }
        let ext = kind == 0 || (kind == 1 && button == 1) ? pollExternal() : nil
        let out = LoomPointerLockBridge.route(id: id, window: windowTag, phase: Int(kind), secondary: button == 1, hasControl: false, sameWindow: true, at: p, external: ext)
        if out.released != nil { finish(out.released, unlock: out.unlock) }
        if out.redraw { requestHostFrame(182) }
        return out.point
    }

    public static func end(in window: LoomRenderWindow) {
        guard let current, current.window === window else { return }
        current.release()
    }

    public static func end() { current?.release() }

    public static func end(on screen: Screen) {
        guard let current, current.screen === screen else { return }
        current.release()
    }

    public func start(at p: CGPoint) { LoomPointerLockBridge.start(id: id, at: p) }
    public func scroll(dx: Double, dy: Double, precise: Bool) { screen?.scrollAction(at: place, dx: dx, dy: dy, precise: precise) }
    public func pinch(by magnification: Double, _ phase: Screen.Pinch) { screen?.pinch(place, by: magnification, phase) }
    public func twist(by degrees: Double, _ phase: Screen.Pinch) { screen?.twist(place, by: degrees, phase) }

    public static func takesKey(_ name: String, modifiers: UInt32) -> Bool {
        guard let look = active else { return false }
        if !capture.isSystem, !LoomPointerLockBridge.shouldReleaseKey(name, modifiers: modifiers) { return false }
        let root = look.root
        let out = LoomPointerLockBridge.takesKey(id: look.id, window: look.windowTag, name: name, modifiers: modifiers, external: look.pollExternal())
        guard out.took else { return false }
        look.finish(out.released, unlock: out.unlock)
        guard out.forward else { return false }
        if RenderWindows.current.stage?.offersKey(name, modifiers: modifiers) != true { _ = root?.takes(name, modifiers: modifiers) }
        return true
    }

    static func holds(_ screen: Screen) -> Bool { current?.screen === screen }

    static func shownHint(on screen: Screen, at time: Double) -> (text: String, elapsed: Double)? {
        let look = current.flatMap { $0.screen === screen ? $0 : nil }
        return LoomPointerLockBridge.shownHint(id: look?.id ?? 0, screenHint: screen.inputCaptureHint, fallback: look == nil ? nil : hint, start: screen.captureHintStart, time: time)
    }
}

extension Screen {
    func startsLook(at p: CGPoint, modifiers: UInt32) -> Bool {
        guard LoomPointerLockBridge.canBegin(
            lookHandlers: runtime.lookHandlers, alreadyLocked: nil, kind: .primaryDown,
            screenHint: inputCaptureHint, fallbackHint: PointerLock.hint,
            hasDisallowedModifier: modifiers & 14 != 0, sameWindow: true, isKeyWindow: true, appActive: painter.isActive(),
            hasModal: top.showsMenu, playbackActive: true, visible: true, containsPoint: CGRect(origin: .zero, size: size).contains(p)
        ), let e = lookTarget(at: p) else { return false }
        return PointerLock.begin(e, on: self, at: p, time: clock.now)
    }

    func shows(_ e: Element) -> Bool {
        guard fieldIsVisible(e) else { return false }
        guard let parent else { return true }
        return parent.nested.values.contains { $0 === self } && hostElement.map(parent.shows) == true
    }

    func look(_ e: Element, _ arguments: [Value]) {
        guard let action = e.style.onLook else { return }
        painter.followsPointer = true
        runtime.perform(action: action, on: e, arguments: arguments)
        requestHostFrame(183)
    }
}
