import CLoomBridge
import Foundation
import LoomBridge
import LoomCore
import LoomGeometry

extension Affine {
    var isUniform: Bool { LoomVectorGeometry.uniformScale(a: a, b: b, c: c, d: d) != nil }

    fileprivate var linear: CGAffineTransform { CGAffineTransform(a: a, b: b, c: c, d: d, tx: 0, ty: 0) }
}

extension VectorContent {
    private func strokeReach(_ n: VectorNode, at t: Affine) -> Double {
        guard n.isStroked else { return 0 }
        let width = Double(n.strokeWidth) * t.magnitude
        return LoomVectorGeometry.strokeReach(width: width, miterLimit: Double(n.miter), mitered: n.join == 0)
    }

    private func paintedArea(_ index: Int, at t: Affine) -> CGRect {
        let n = nodes[index]
        guard n.group else {
            let edge = strokeReach(n, at: t)
            return pathBounds(n, at: t).insetBy(dx: -edge, dy: -edge)
        }
        var area = CGRect.null, child = index + 1
        while child < Int(n.end) {
            area = area.union(paintedArea(child, at: affine(nodes[child].transform).then(t)))
            child = Int(nodes[child].end)
        }
        guard n.effect >= 0, !area.isNull else { return area }
        let reach = -CGFloat(effects[Int(n.effect)].reach(at: t.linear))
        return area.insetBy(dx: reach, dy: reach)
    }

    private func effectReach(_ index: Int, at t: Affine) -> Double {
        let n = nodes[index]
        guard n.group else { return 0 }
        var inner = 0.0, child = index + 1
        while child < Int(n.end) {
            inner = max(inner, effectReach(child, at: affine(nodes[child].transform).then(t)))
            child = Int(nodes[child].end)
        }
        return inner + (n.effect >= 0 ? Double(effects[Int(n.effect)].reach(at: t.linear)) : 0)
    }

    fileprivate func effectMargin(around frame: CGRect, at t: Affine) -> Int {
        var margin = 0.0, child = 0
        func visit(_ index: Int, _ at: Affine) {
            let n = nodes[index]
            guard n.group else { return }
            guard n.effect < 0 else {
                let area = paintedArea(index, at: at)
                guard !area.isNull else { return }
                let across = max(frame.minX - area.minX, area.maxX - frame.maxX), down = max(frame.minY - area.minY, area.maxY - frame.maxY)
                margin = max(margin, min(effectReach(index, at: at), Double(max(across, down))))
                return
            }
            var child = index + 1
            while child < Int(n.end) {
                visit(child, affine(nodes[child].transform).then(at))
                child = Int(nodes[child].end)
            }
        }
        while child < nodes.count {
            visit(child, affine(nodes[child].transform).then(t))
            child = Int(nodes[child].end)
        }
        return PictureFrame.margin(margin, around: frame.size)
    }
}

enum PictureFrame {
    static let side = 4096.0, pixels = Double(1 << 23)

    static func margin(_ wanted: Double, around size: CGSize) -> Int {
        let width = Double(size.width), height = Double(size.height), longer = max(width, height)
        let half = (width + height) / 2, room = Double(VectorEffectBudget.largestGroup) - width * height
        guard wanted > 0, room > 0 else { return 0 }
        let fitting = ((half * half + room).squareRoot() - half) / 2
        return Int(min(wanted.rounded(.up), max(64, longer), fitting, (side - longer) / 2))
    }
}

private final class VectorEffectMargin {
    let place: Affine
    let width, height, margin: Int

    init(_ content: VectorContent, width: Int, height: Int, at place: Affine) {
        (self.place, self.width, self.height) = (place, width, height)
        margin = content.effectMargin(around: CGRect(x: 0, y: 0, width: width, height: height), at: place)
    }
}

extension LoomVector {
    fileprivate func effectMargin(width: Int, height: Int, at place: Affine) -> Int {
        guard !content.effects.isEmpty else { return 0 }
        if let last = renderCache as? VectorEffectMargin, last.width == width, last.height == height, last.place == place { return last.margin }
        let next = VectorEffectMargin(content, width: width, height: height, at: place)
        renderCache = next
        return next.margin
    }
}

extension LoomVector {
    func pixels(width: Int, height: Int, current: Ink, icon: Images.Icon? = nil, plate: Ink? = nil, tint: UInt32? = nil) -> [UInt8]? {
        let sides = 1...Int(PictureFrame.side)
        guard sides ~= width, sides ~= height, size.width > 0, size.height > 0 else { return nil }
        let whole = CGRect(x: 0, y: 0, width: width, height: height), parts = icon?.parts(size, in: whole), rect = parts?.picture ?? whole
        let inside = Affine(content.fit(size)).then(.scale(Double(rect.width / size.width), Double(rect.height / size.height)))
            .then(.translation(Double(rect.minX), Double(rect.minY))).then(parts?.turn ?? Affine())
        let margin = effectMargin(width: width, height: height, at: inside)
        let area = parts?.plate?.0 ?? .zero, bytes = encoded()
        let placement = LoomVectorPlacement(sx: inside.a, sy: inside.d, tx: inside.tx, ty: inside.ty, margin: margin,
            plate: LoomPictureRect(x: area.minX, y: area.minY, width: area.width, height: area.height),
            radius: parts?.plate?.1.tl ?? 0, color: plate?.packed ?? 0)
        let applied = parts?.plate == nil ? UInt64.max : tint.map(UInt64.init) ?? .max
        return try? loom_picture_vector(width, height, current.packed, applied, placement, bytes, bytes.count).bytes()
    }
}
