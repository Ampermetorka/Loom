import Foundation
import LoomApp
import LoomCore

package protocol LoomPageHolder: LoomPlatformView {
    var page: Page? { get }
    var session: LoomRustSession { get }
    var text: TextSystem { get }
    var reducedMotion: Bool { get }
    var dragThreshold: CGFloat { get }
    var held: (work: DispatchWorkItem, point: CGPoint)? { get set }
    var windowPress: CGPoint? { get set }
    var pressesEntry: Bool { get set }
    var makeRevealIcon: LoomRevealIconFactory? { get }
    var onRevealChange: ((String?) -> Void)? { get }
    var rowIcons: [String: (holder: LoomPlatformLayer, icon: LoomRevealIcon)] { get set }
    var rowIconSerial: Int { get set }
    var reveal: (flags: UInt8, id: String)? { get set }
    func pressReachesWindow(_ cursor: CGPoint?) -> Bool
    func takeFocus()
    func showCursor(_ name: String)
    func tickReveal()
    @discardableResult func send(_ event: [LoomApp.Value], editor: LoomApp.Value?) -> Bool
}

package extension LoomPageHolder {
    var isRevealActive: Bool { (reveal?.flags ?? 0) & 2 != 0 }
    var isRevealOpen: Bool { (reveal?.flags ?? 0) & 4 != 0 }
    var isTrackingReveal: Bool { (reveal?.flags ?? 0) & 8 != 0 }

    @discardableResult func pointer(_ kind: Int, at place: CGPoint, window point: CGPoint, flags: UInt, _ extra: [LoomApp.Value]) -> Bool {
        guard page?.closed == false else { return false }
        let p = kind == 3 && !bounds.contains(place) ? CGPoint(x: bounds.midX, y: bounds.midY) : place
        let input: [LoomApp.Value] = kind == 7 ? [.int(kind)] : [.int(kind), .double(p.x), .double(p.y)] + extra
        guard let answer = session.pointer(input, window: point, flags: flags, time: Date().timeIntervalSince1970, threshold: dragThreshold) else {
            page?.sourceFailed(PageFailure(.refused, .action))
            return true
        }
        if kind < 2 { held?.work.cancel(); held = nil } else if kind == 6 { held?.point = p }
        if answer.hold >= 0 {
            let work = DispatchWorkItem { [weak self] in
                guard let self, let press = held?.point, window != nil else { return }
                if session.pointer([.int(12), .double(press.x), .double(press.y), .bool(windowPress == nil || pressReachesWindow(nil))], window: point, flags: flags, time: Date().timeIntervalSince1970)?.changed == true { needsLayout = true }
            }
            held = (work, p)
            LoomView.scheduleLongPressWork(answer.hold, work)
        }
        if kind == 0 { pressesEntry = false }
        if kind == 0 { windowPress = answer.flags & 16 == 0 ? nil : window?.frame.origin }
        if answer.flags & 1 != 0 {
            if answer.flags & 32 != 0 {
                pressesEntry = kind == 0 && session.document.has(.keyEntry)
                send([.int(16), .null, .double(p.x), .double(p.y), kind == 0 ? extra.first ?? .int(1) : .int(1), .bool(LoomModifierFlags(rawValue: flags).contains(.shift))], editor: nil)
            }
            takeFocus()
        }
        if reveal != nil || (kind == 3 && extra.first != .double(0) && answer.changed) { noteReveal() }
        showCursor(answer.cursor)
        if answer.changed { needsLayout = true }
        var uncovered = answer.glass
        if kind == 1, answer.flags & 64 == 0, let name = uncovered.text() { text.hostRegistry.entry(name)?.layout.onSpoilerReveal?() }
        return answer.flags & 4 != 0
    }

    func dropReveal() {
        for entry in rowIcons.values { entry.icon.setPlaying(false) }
        rowIcons.removeAll()
        if reveal != nil { reveal = nil; onRevealChange?(nil) }
    }
    private func noteReveal() {
        guard var reply = session.handle?.observe([.string("openRow"), .bool(makeRevealIcon != nil)]),
              let flags = reply.byte(), flags & 1 != 0, let id = reply.text() else { dropReveal(); return }
        if flags & 16 != 0 { tickReveal() }
        if let icons = LoomRevealIcon.buttons(&reply, makeRevealIcon, text.scale, &rowIcons, &rowIconSerial) {
            _ = session.accept([.string("rowIcons"), .list(icons)])
        }
        let previous = reveal?.id
        reveal = (flags, id)
        if previous != id { onRevealChange?(id) }
    }
    func closeReveal(animated: Bool) {
        guard reveal != nil, session.accept([.string("closeRows"), .double(Date().timeIntervalSince1970), .bool(animated && !reducedMotion), .bool(false)]) != nil else { return }
        noteReveal()
        needsLayout = true
    }
}

package extension LoomRustSession {
    func pointer(_ input: [Value], window: CGPoint, flags: UInt, time: Double, threshold: Double = LoomPressTravel.dragThreshold, age: Double = 0, external: Bool = false, opening: ((inout LoomRustReader, () -> [Int]?) -> [Int]?)? = nil) -> (changed: Bool, flags: UInt8, cursor: String, hold: Double, bar: Int, glass: LoomRustReader)? {
        var result: (changed: Bool, flags: UInt8, cursor: String, hold: Double, bar: Int, glass: LoomRustReader)?
        _ = accept([.string(opening == nil ? "pointer" : "pointerDown"), .list(input), .double(window.x), .double(window.y), .int(Int(flags)), .double(time), .bool(LoomView.buttonPointer), .double(threshold), .double(age), .bool(external)], opening: opening) {
            if let changed = $0.byte(), let flags = $0.byte(), let cursor = $0.text(), let hold = $0.double(), let bar = $0.count() {
                result = (changed != 0, flags, cursor, hold, bar, $0)
            }
        }
        if result?.changed == true { dirty = true }
        return result
    }
}
