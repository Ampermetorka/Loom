import Foundation
import LoomCore

public struct StreamedText {
    let plan: LoomTextStreamPlan
    let old: (placed: Typesetter.Placed, origin: CGPoint, suffix: CGRect)?
    private let start: Double

    init?(from old: (placed: Typesetter.Placed, frame: CGRect, origin: CGPoint), to new: Typesetter.Placed, size: CGSize, interrupting running: StreamedText?, _ type: Typesetter, at time: Double) {
        guard [old.placed, new].allSatisfy({ $0.block.lines <= 1 && $0.content.streams }) else { return nil }
        let transition = LoomTextStreamPlan.Transition(
            old: old.placed.string, new: new.string,
            aligned: old.placed.align == .start && new.align == .start,
            hasRightToLeft: [old.placed, new].contains { LoomTextDirection.containsRightToLeft($0.string) },
            oldSize: old.frame.size, newSize: size, oldOutset: old.placed.outset, newOutset: new.outset,
            interrupted: running?.visiblePrefix(at: time)
        ) { isOld, prefix in
            let placed = isOld ? old.placed : new, bytes = Int(Typesetter.bytes(of: new.string, from: 0, to: prefix).upperBound)
            guard bytes > 0, let caret = type.edges(placed.block, [bytes])?.first else { return nil }
            return (placed.origin.x + CGFloat(placed.block.lead(0, width: placed.width, align: placed.align)), CGFloat(caret))
        }
        plan = transition.plan
        self.old = transition.outgoingSuffix.map { (old.placed, old.origin, $0) }
        start = time
    }

    func isRunning(at time: Double) -> Bool { plan.isRunning(at: time - start) }

    func outgoing(at time: Double) -> Double { LoomTextStreamPlan.outgoing(at: time - start) }

    func visiblePrefix(at time: Double) -> CGFloat { plan.visiblePrefix(at: time - start) }

    func strips(at time: Double, on c: Canvas) -> [MaskStrip] {
        let area = c.t.area(plan.cover), elapsed = time - start, shown = plan.visiblePrefix(at: elapsed), scale = c.scale, width = LoomTextStreamPlan.edgeWidth / CGFloat(MaskStrip.steps)
        func place(_ x: CGFloat) -> Double { min(area.right, max(area.left, ((Double(x) * c.t.a + c.t.tx) * scale).rounded() / scale)) }
        func strip(_ left: Double, _ right: Double, _ alpha: Double) -> MaskStrip { MaskStrip(area: Area(left: left, top: area.top, right: right, bottom: area.bottom), alpha: alpha) }
        return [strip(area.left, place(shown), 1)] + (0..<MaskStrip.steps).compactMap { step in
            let x = shown + CGFloat(step) * width, alpha = plan.opacity(at: x + width / 2, elapsed: elapsed)
            return alpha > 0 ? strip(place(x), place(x + width), alpha) : nil
        }
    }
}
