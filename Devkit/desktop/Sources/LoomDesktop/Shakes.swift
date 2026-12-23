import CLoomHost
import Foundation
import LoomCore

struct Shakes {
    private struct Shake {
        let link: ElementLink
        let cell: Int?
        let start: Double
    }

    private var shakes: [Shake] = []

    var isEmpty: Bool { shakes.isEmpty }

    mutating func begin(_ e: Element, cell: Int? = nil, at time: Double) {
        shakes.removeAll { $0.link.element === e && $0.cell == cell }
        shakes.append(Shake(link: e.link, cell: cell, start: time))
    }

    mutating func removeSettled(at time: Double) {
        shakes.removeAll { $0.link.element == nil || time - $0.start >= LoomShakeMotion.duration }
    }

    func offset(_ e: Element, cell: Int? = nil, at time: Double) -> Double? {
        guard let shake = shakes.first(where: { $0.link.element === e && $0.cell == cell }) else { return nil }
        return LoomShakeMotion.offset(at: max(0, time - shake.start))
    }
}

extension Painter {
    func shaken(_ e: Element, cell: Int? = nil, _ canvas: Canvas) -> Canvas {
        guard !shakes.isEmpty, let offset = shakes.offset(e, cell: cell, at: time) else { return canvas }
        var c = canvas
        c.t = c.t.moved(offset, 0)
        again(1.0 / 60)
        return c
    }
}

extension Screen {
    func wantShake(_ id: String, silent: Bool) {
        wantedShakes[id] = silent
        loom_host_redraw()
    }

    func shake(_ id: String, silent: Bool) {
        let found = input(id) ?? element(withId: id)
        if let found, found.kind == .codeField, silent { return shakeEmptyCell(found) }
        if let found, found.kind != .keyEntry { painter.shakes.begin(found, at: clock.now) }
        if !silent { Self.beep() }
    }
}
