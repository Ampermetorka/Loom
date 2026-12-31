import CLoomBridge
import LoomCore

struct StrokeDash {
    let pattern: [Double]
    let phase: Double
    let scale: Double

    init?(_ pattern: [Double], phase: Double, scale: Double) {
        let pattern = pattern.prefix(32).map { max(0, $0) }
        guard loom_stroke_shifted(pattern, pattern.count, phase, scale) else { return nil }
        (self.pattern, self.phase, self.scale) = (pattern, phase, scale)
    }
}

final class StrokeOutlines {
    fileprivate let handle = loom_stroke_outlines()
    fileprivate var path = VectorContent()

    deinit { _ = loom_bridge_free(handle.id) }
}

extension VectorContent {
    func steps(_ node: VectorNode, stroke: StrokeTrim, dash: StrokeDash?, outlines: StrokeOutlines, _ visit: (VectorVerb, VectorStepPoints) -> Void) -> Bool {
        let part = LoomStrokePart(verb: Int(node.verbStart), count: Int(node.verbCount), point: Int(node.pointStart),
                                  start: stroke.start, end: stroke.end, phase: dash?.phase ?? 0, scale: dash?.scale ?? 1)
        let pattern = dash?.pattern ?? []
        func cut(_ path: inout VectorContent) -> LoomStrokeSize {
            loom_stroke_trace(outlines.handle.id, part, verbs, verbs.count, points, points.count, pattern, pattern.count,
                              &path.verbs, path.verbs.count, &path.points, path.points.count)
        }
        var result = cut(&outlines.path)
        if result.verbs > outlines.path.verbs.count || result.points > outlines.path.points.count {
            outlines.path.verbs = Array(repeating: 0, count: max(64, result.verbs))
            outlines.path.points = Array(repeating: 0, count: max(256, result.points))
            result = cut(&outlines.path)
        }
        if result.verbs > 0 {
            var traced = VectorNode()
            traced.verbCount = Int32(result.verbs)
            outlines.path.steps(traced, visit)
        }
        return result.complete
    }
}
