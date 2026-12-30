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
}
