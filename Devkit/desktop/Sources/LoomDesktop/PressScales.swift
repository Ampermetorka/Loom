import Foundation
import LoomCore

struct PressScales {
    private struct Motion {
        weak var element: Element?
        let from: Double
        let to: Double
        let start: Double

        func scale(at time: Double) -> Double {
            isMoving(at: time) ? to + (from - to) * PressScales.spring.remaining(at: max(0, time - start)) : to
        }

        func isMoving(at time: Double) -> Bool { from != to && time - start < PressScales.duration }
    }

    static let duration = 0.3
    static let spring = LoomSpringCurve(mass: 5, stiffness: 900, damping: 88, settlingIn: duration)

    private(set) weak var target: Element?
    private var isDown = false
    private var reducesMotion = false
    private var motions: [Motion] = []

    var isEmpty: Bool { motions.isEmpty }

    static func dims(_ e: Element) -> Bool {
        let s = e.style
        guard s.pressOpacity < 1, s.pressScale == 1 || LoomGlassTouchPlan.target(e) != nil, s.pressColor == nil, s.hoverColor == nil, s.ripple == nil, !Field.takes(e) else { return false }
        return ![.toggle, .slider, .stepSlider, .segments, .chart, .chartPreview, .chartLegend].contains(e.kind)
    }

    private static func scales(_ e: Element) -> Bool {
        guard ![.toggle, .segments, .chart, .chartLegend].contains(e.kind) else { return false }
        return !e.style.disabled && e.style.pressScale != 1 && LoomGlassTouchPlan.target(e) == nil
    }

    mutating func begin(_ e: Element, at time: Double, reducesMotion: Bool) {
        end(at: time)
        guard Self.scales(e) else { return }
        target = e
        self.reducesMotion = reducesMotion
        track(inside: true, at: time)
    }

    mutating func track(inside: Bool, at time: Double) {
        guard let e = target, inside != isDown else { return }
        isDown = inside
        let old = motions.firstIndex { $0.element === e }.map { motions.remove(at: $0) }
        let to = inside ? Double(e.style.pressScale) : 1
        let from = reducesMotion ? to : inside ? old?.scale(at: time) ?? 1 : old?.to ?? 1
        motions.append(Motion(element: e, from: from, to: to, start: time))
    }

    mutating func end(at time: Double) {
        track(inside: false, at: time)
        target = nil
        isDown = false
    }

    mutating func removeSettled(at time: Double) {
        guard !motions.isEmpty else { return }
        motions.removeAll { $0.element == nil || $0.to == 1 && !$0.isMoving(at: time) }
    }

    func current(_ e: Element, at time: Double) -> (scale: Double, isMoving: Bool)? {
        guard !motions.isEmpty, let motion = motions.first(where: { $0.element === e }) else { return nil }
        return (motion.scale(at: time), motion.isMoving(at: time))
    }
}
