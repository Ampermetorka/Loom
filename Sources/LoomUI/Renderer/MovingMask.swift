import CLoomBridge
import CLoomHost
import Foundation
import LoomCore

typealias MaskStrip = LoomMaskStrip

extension LoomMaskStrip {
    static let steps = 12

    var area: Area { Area(left: left, top: top, right: right, bottom: bottom) }

    init(area: Area, alpha: Double) {
        self.init(left: area.left, top: area.top, right: area.right, bottom: area.bottom, alpha: alpha)
    }

    static func cut(_ mask: LoomMovingMask, _ area: Area, scale: Double, by: Double = 1, from: Double = 0) -> [MaskStrip] {
        let capacity = steps * 2 + 2
        var strips = [MaskStrip](repeating: MaskStrip(), count: capacity)
        let count = loom_mask_strips(mask, MaskStrip(area: area, alpha: 0), scale, by, from, &strips, capacity)
        strips.removeLast(capacity - count)
        return strips
    }
}

struct TextReveal {
    let from: Double
    let to: Double
    let progress: Double

    func count(of total: Int) -> Int { LoomRevealSteps.count(from: from, to: to, total: total, at: progress) }
}

extension Typesetter.Placed {
    func bands(_ reveal: TextReveal, at place: CGPoint, in size: CGSize) -> [CGRect]? {
        let text = string, total = text.utf16.count, count = reveal.count(of: total)
        guard count > 0 else { return [] }
        guard count < total else { return nil }
        let letter = (text as NSString).rangeOfComposedCharacterSequence(at: count).location
        let end = Int(Typesetter.bytes(of: text, from: 0, to: letter).upperBound)
        var top: CGFloat = 0
        for line in 0..<block.lines {
            let isLast = line == block.lines - 1, metrics = block.lineMetrics[line]
            let bottom = isLast ? max(size.height, top) : place.y + origin.y + CGFloat(block.baselines[line]) + metrics.descent + max(2, metrics.leading)
            guard end < (isLast ? block.end(line) : block.start(line + 1)) else {
                top = bottom
                continue
            }
            let shown = rects(block.start(line)..<end).map { rect in
                let left = block.mirrored[line] ? place.x + rect.minX : 0
                return CGRect(x: left, y: top, width: max(0, place.x + rect.maxX - left), height: max(0, bottom - top))
            }
            return [CGRect(x: 0, y: 0, width: size.width, height: top)] + shown
        }
        return nil
    }
}
