import CLoomHost
import Foundation
import LoomCore

extension Screen {
    public func segmentFrames(of e: Element) -> [CGRect] {
        #if LOOM_PORTABLE && !canImport(CoreText)
        if drawsRustPage { return hostedPage?.segmentFrames(of: e) ?? [] }
        #endif
        return painter.segmentFrames(of: e)
    }

    public func scrollsTitles(_ e: Element) -> Bool {
        guard e.kind == .segments else { return false }
        #if LOOM_PORTABLE && !canImport(CoreText)
        if drawsRustPage { return hostedPage?.scrollsTitles(e) == true }
        #endif
        return painter.scrollsTitles(e)
    }

    func pressGlass(_ e: Element, _ p: CGPoint) {
        pressOutsideGlass(e, at: p)
        endGlassPull(animated: false)
        guard !reducesMotion, case let .glass(target) = LoomGlassTouchPlan.answer(to: e) else { return }
        glassPull = LoomGlassPull(on: target, at: p) { [weak painter] in
            painter?.setExternalGlassPress($0, to: $1 ?? .identity, timing: $2.timing)
            return painter != nil
        }
        guard painter.glass.enabled, let local = local(p, in: target) else { return }
        let id = ObjectIdentifier(target)
        if let held = painter.swells[id], held.element === target {
            held.press.press(at: local, time: GlassClock.now())
        } else {
            painter.swells[id] = PressGlass(target, at: local)
        }
        requestHostFrame(171)
    }

    func dragGlass(_ p: CGPoint) {
        if let held = heldGlow, let e = glassPull?.element, let at = local(p, in: e) {
            held.press.drag(to: at, time: GlassClock.now())
            requestHostFrame(172)
        }
        dragToggle(p)
    }

    func dragPress(_ e: Element, to p: CGPoint) {
        painter.leftPress = pressedHit(e, at: p) == nil ? e : nil
        dragOutsideGlass(to: p)
        glassPull?.drag(to: p)
    }

    private var heldGlow: PressGlass? { glassPull?.element.flatMap { painter.swells[ObjectIdentifier($0)] } }

    private func endGlassPull(at p: CGPoint? = nil, animated: Bool) {
        guard let pull = glassPull else { return }
        if let held = heldGlow {
            let at = p.flatMap { point in pull.element.flatMap { local(point, in: $0) } }
            held.press.endPress(at: at ?? held.press.pointer, time: GlassClock.now())
        }
        glassPull = nil
        pull.end(animated: animated)
    }

    func releaseGlass(_ p: CGPoint, modifiers: UInt32) -> Bool {
        releaseOutsideGlass()
        endGlassPull(at: p, animated: true)
        return releaseToggle(p, modifiers: modifiers)
    }

    func releasePoint(_ p: CGPoint, on e: Element) -> CGPoint? {
        fieldIsVisible(e) && !e.style.disabled && !isBusy(e) ? local(p, in: e) : nil
    }

    func cancelGlass() {
        for child in nested.values { child.cancelGlass() }
        releaseOutsideGlass()
        let pulled = glassPull != nil
        endGlassPull(animated: true)
        if painter.toggleDrag?.motion.isDragged == true { painter.pressed = nil }
        let dropped = dropToggle()
        if pulled || dropped { requestHostFrame(173) }
    }
}
