import CLoomHost
import Foundation
import LoomCore

extension Screen {
    private static func unit(_ e: Element) -> CGFloat { LoomToggleDrag.unit(e.layerFrame.size) }

    func liftToggle(_ e: Element, _ p: CGPoint) -> Bool {
        let found = e.kind == .toggle ? e : hit(p, { $0.kind == .toggle && !$0.style.disabled })?.element
        guard let toggle = found, !toggle.style.disabled, painter.below(e, toggle), let local = inside(p, of: toggle) else { return false }
        painter.toggleDrag = LoomToggleDrag.Session(element: toggle, at: local, shown: isOn(toggle), value: currentValue(toggle.style) != 0)
        return true
    }

    func dragToggle(_ p: CGPoint) {
        guard let e = painter.toggleDrag?.element, let local = inside(p, of: e) else { return }
        if painter.toggleDrag?.move(to: local, unit: Self.unit(e)) == true { requestHostFrame(270) }
    }

    @discardableResult
    func dropToggle() -> Bool {
        defer { painter.toggleDrag = nil }
        return painter.toggleDrag?.element != nil
    }

    func cancelToggle() -> Bool {
        var cancelled = false
        for child in nested.values where child.cancelToggle() { cancelled = true }
        guard painter.toggleDrag?.element != nil else {
            painter.toggleDrag = nil
            return cancelled
        }
        if drawsRustPage { hostedPointer([[.int(7)]], at: .zero, modifiers: 0) }
        painter.toggleDrag = nil
        painter.pressed = nil
        endPress()
        requestHostFrame(271)
        return true
    }

    func releaseToggle() -> Bool {
        let drag = painter.toggleDrag
        dropToggle()
        guard let drag, drag.motion.isDragged else { return false }
        painter.pressed = nil
        return true
    }

    func isOn(_ toggle: Element) -> Bool { (drawsRustPage ? rustSide(of: toggle) : nil) ?? (currentValue(toggle.style) != 0) }
}
