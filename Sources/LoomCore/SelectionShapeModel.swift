import CLoomBridge
import Foundation
import LoomGeometry

public enum LoomSelectionShapeModel {
    public enum Step: Equatable { case move(CGPoint), line(CGPoint), curve(CGPoint, CGPoint, CGPoint), close }

    public static func steps(_ rects: [CGRect], radius: CGFloat) -> [Step] {
        guard (1...1_048_576).contains(rects.count) else { return [] }
        let lines = rects.map(LoomControlRect.init)
        var steps = Array(repeating: LoomInkPathStep(), count: min(lines.count * 10, 4096))
        let count = loom_ink_selection(lines, lines.count, radius, &steps, steps.count)
        if count > steps.count {
            steps = Array(repeating: LoomInkPathStep(), count: count)
            guard loom_ink_selection(lines, lines.count, radius, &steps, count) == count else { return [] }
        }
        return steps.prefix(count).map { step in
            let point = CGPoint(x: step.x, y: step.y)
            switch step.kind {
            case 0: return .move(point)
            case 1: return .line(point)
            case 2: return .curve(CGPoint(x: step.ax, y: step.ay), CGPoint(x: step.bx, y: step.by), point)
            default: return .close
            }
        }
    }

    public static func radius(lineHeight: CGFloat) -> CGFloat {
        loom_selection_radius(lineHeight)
    }

    public static func band(baseline: CGFloat, lineHeight: CGFloat, metrics: LoomLineMetrics) -> (y: CGFloat, height: CGFloat) {
        let r = loom_selection_band(baseline, lineHeight, metrics.descent, metrics.leading)
        return (r.y, r.height)
    }
}
