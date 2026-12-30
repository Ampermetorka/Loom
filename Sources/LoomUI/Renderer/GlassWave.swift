import CLoomBridge
import CLoomHost
import Foundation
import LoomBridge
import LoomCore

final class GlassWave {
    private let motion: LoomBridgeObject?
    private var steps = [LoomWaveStep](repeating: LoomWaveStep(), count: Int(LOOM_WAVE_STEPS))

    private init(capturing: Bool) { motion = try? LoomBridgeObject(loom_wave_open(capturing)) }

    static func of(_ e: Element, capturing: Bool) -> GlassWave {
        if let known = e.renderObject as? GlassWave { return known }
        let made = GlassWave(capturing: capturing)
        e.renderObject = made
        return made
    }

    func draw(_ look: LoomWaveLook, _ stage: LoomWaveStage, _ c: Canvas, _ bounds: CGRect) -> Bool {
        guard let motion else { return false }
        let drawing = loom_wave_draw(motion.id, look, stage, &steps, steps.count)
        paint(drawing, c, bounds)
        return drawing.moving
    }

    private func paint(_ drawing: LoomWaveDrawing, _ c: Canvas, _ bounds: CGRect) {
        if c.alpha < 1, c.faded({ self.paint(drawing, $0, bounds); return true }) { return }
        let first = Ink(drawing.first), last = Ink(drawing.last), angle = atan2(c.t.b, c.t.a) * 180 / .pi + 90
        if drawing.bar > 0 {
            let bar = CGRect(x: 0, y: 0, width: bounds.width, height: drawing.bar)
            return c.fill(bar, Radii(drawing.bar / 2).clamped(bar.size), nil, gradient: Gradient(stops: [(0, first), (1, last)], angle: angle))
        }
        c.clipping(bounds, Radii()) { c in
            for step in steps.prefix(drawing.steps) {
                let p = step.points, alpha = step.opacity * c.alpha
                switch step.kind {
                case LOOM_WAVE_MOVE:
                    loom_path_begin()
                    loom_path_move(p.4, p.5)
                case LOOM_WAVE_LINE: loom_path_line(p.4, p.5)
                case LOOM_WAVE_CUBIC: loom_path_cubic(p.0, p.1, p.2, p.3, p.4, p.5)
                case LOOM_WAVE_CLOSE: loom_path_close()
                case LOOM_WAVE_SHADOW: loom_path_fill(Ink(0, 0, 0, alpha).packed, false)
                default:
                    loom_gradient(Float(angle))
                    loom_gradient_stop(p.0, first.opaque(alpha).packed)
                    loom_gradient_stop(p.1, last.opaque(alpha).packed)
                    loom_path_fill(0, false)
                }
            }
        }
    }
}

extension Painter {
    func glassWave(_ e: Element, _ c: Canvas, _ bounds: CGRect) -> Bool {
        guard bounds.width > 0, bounds.height > 0 else { return false }
        let capturing = GlassHost.capturing || clock.usesRecordedTime
        let fields: LoomRecord?
        if case let .record(record) = e.style.glassWave { fields = record } else { fields = nil }
        func number(_ key: String) -> Double { fields?[key]?.asDouble ?? .nan }
        let colors = fields?["colors"]?.asList ?? [], seed = fields?["seed"]?.asInt
        func end(_ index: Int) -> Ink {
            let value = index < colors.count ? colors[index] : colors.first ?? .null
            return palette.ink(value == .null ? e.effectiveForeground : ColorRef(value), "accent")
        }
        let look = LoomWaveLook(rest: number("rest"), maximum: number("max"), crests: number("crests"), amplitude: number("amplitude"), travel: number("travel"), disc: number("disc"),
                                seed: Int64(seed ?? 0), seeded: seed != nil, flat: fields?["flat"]?.isTruthy ?? false, animated: fields?["animated"].map { $0 == .null || $0.isTruthy } ?? true)
        let stage = LoomWaveStage(level: e.style.value, time: time, width: bounds.width, height: bounds.height, first: end(0).parts, last: end(1).parts, place: (c.t.a, c.t.b, c.t.c, c.t.d, c.t.tx, c.t.ty),
                                  still: reducesMotion, active: capturing || RenderWindows.isActive)
        return GlassWave.of(e, capturing: capturing).draw(look, stage, c, bounds)
    }
}

private extension Ink {
    init(_ parts: (Double, Double, Double, Double)) { self.init(parts.0, parts.1, parts.2, parts.3) }
    var parts: (Double, Double, Double, Double) { (r, g, b, a) }
}
