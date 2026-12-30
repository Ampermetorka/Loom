import CLoomHost
import Foundation
import LoomCore

enum ElementMask {
    struct Stroke {
        let width: Double
        let cap: UInt32
        let join: UInt32
        let trim: StrokeTrim?
    }

    case shape(CGRect, radius: Double)
    case path(VectorContent, VectorNode, box: CGRect, strokes: [Stroke], evenOdd: Bool)
    case image(UInt32, CGSize, mode: String)
    case vectorImage(LoomVector)
    case content(Element)
    case outline([CGPoint])

    static func isPath(_ e: Element) -> Bool { e.style.mask.fields?["path"]?.asString != nil }
    static func isAbsent(_ e: Element) -> Bool { e.style.mask.isNull || e.style.mask.asString?.isEmpty == true }
}

enum GroupMix: UInt32 {
    case mask, over, erase, outside
}

extension Canvas {
    func grouped(_ area: Area, clears: Bool, _ body: () -> Bool) -> Bool {
        let whole = pixels(area).insetBy(dx: -1, dy: -1), side = scale
        guard loom_group_begin(Float(Double(whole.minX) / side), Float(Double(whole.minY) / side), Float(Double(whole.width) / side), Float(Double(whole.height) / side), clears) else { return false }
        return body()
    }

    func finish(_ mix: GroupMix, opacity: Double = 1) -> Bool { loom_group_end(mix.rawValue, Float(opacity)) }
}
