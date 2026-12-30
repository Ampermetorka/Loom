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

extension Screen {
    public func wantShake(_ id: String, whole: Bool, silent: Bool) {
        wantedShakes.removeAll { $0.id == id }
        wantedShakes.append((id, whole, silent))
        requestHostFrame(266)
    }
}
