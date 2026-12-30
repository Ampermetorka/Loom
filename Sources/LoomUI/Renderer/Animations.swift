import CLoomBridge
import Foundation
import LoomCore
import LoomCoreAnimation
import LoomGeometry

protocol Blended: Equatable {
    func blended(_ to: Self, _ t: Double) -> Self
}

extension Double: Blended {
    func blended(_ to: Double, _ t: Double) -> Double { self + (to - self) * t }
}

extension CGPoint: Blended {
    func blended(_ to: CGPoint, _ t: Double) -> CGPoint { CGPoint(x: Double(x).blended(Double(to.x), t), y: Double(y).blended(Double(to.y), t)) }
}

extension CGSize: Blended {
    func blended(_ to: CGSize, _ t: Double) -> CGSize {
        CGSize(width: max(0, Double(width).blended(Double(to.width), t)), height: max(0, Double(height).blended(Double(to.height), t)))
    }
}

extension LoomRotation3D: Blended {
    func blended(_ to: LoomRotation3D, _ t: Double) -> LoomRotation3D {
        var out = to
        for axis in 0..<3 {
            out.degrees[axis] = to.degrees[axis] - (to.degrees[axis] - degrees[axis]).remainder(dividingBy: 360) * (1 - t)
        }
        out.depth = (isZero ? to.depth : depth).blended(to.isZero ? depth : to.depth, t)
        return out
    }
}

struct Turn {
    var sx = 1.0, sy = 1.0, angle = 0.0, x = 0.0, y = 0.0
    var spin = LoomRotation3D()
    var matrix: LoomTransform3D?
    let anchor: CGPoint

    init(_ e: Element) {
        let s = e.style
        sx = Double(s.scale * s.scaleX) * (s.flipsForRightToLeft ? -1 : 1)
        sy = Double(s.scale * s.scaleY)
        angle = Double(s.rotation)
        x = Double(s.offsetX)
        y = Double(s.offsetY)
        if !s.rotation3D.isNull, let rotation = LoomRotation3D(s.rotation3D) { spin = rotation }
        if !s.transform.isNull { matrix = LoomTransform3D(e) }
        anchor = s.transformAnchor
    }

    func pose(_ frame: CGRect) -> Affine {
        let place = Affine.translation(Double(frame.minX), Double(frame.minY))
        guard matrix != nil || sx != 1 || sy != 1 || angle != 0 || x != 0 || y != 0 || !spin.isZero else { return place }
        let w = Double(frame.width * anchor.x), h = Double(frame.height * anchor.y)
        var pose = Affine.translation(-w, -h)
        if let matrix {
            pose = pose.then(matrix.flat(spin, size: frame.size, anchor: anchor))
        } else if !spin.isZero {
            pose = pose.then(Affine(flat: spin.transform.flattened(around: CGPoint(x: frame.width * (0.5 - anchor.x), y: frame.height * (0.5 - anchor.y)))))
        }
        return pose.then(.rotation(angle * .pi / 180)).then(.scale(sx, sy)).then(.translation(w + x, h + y)).then(place)
    }

    var isDeep: Bool { matrix != nil || !spin.isZero }

    func whole(_ frame: CGRect) -> Homography? {
        guard isDeep, let tilted = Homography(tilted: matrix?.turned(by: spin) ?? spin.transform) else { return nil }
        let w = Double(frame.width * anchor.x), h = Double(frame.height * anchor.y)
        let rest = Affine.rotation(angle * .pi / 180).then(.scale(sx, sy)).then(.translation(w + x + Double(frame.minX), h + y + Double(frame.minY)))
        return Homography(.translation(-w, -h)).then(tilted).then(Homography(rest))
    }
}

enum PathFrame {
    static func fit(_ box: CGRect, in size: CGSize) -> Affine {
        let t = LoomPathPlacement.fit(box, in: size)
        return Affine(a: Double(t.a), b: Double(t.b), c: Double(t.c), d: Double(t.d), tx: Double(t.tx), ty: Double(t.ty))
    }

}

final class Animations {
    private(set) var lending = false
    private var left: [ObjectIdentifier: (element: Element, frame: CGRect)] = [:]

    func leave(_ e: Element, _ frame: CGRect) {
        if left[ObjectIdentifier(e)] == nil { left[ObjectIdentifier(e)] = (e, frame) }
        lending = true
    }

    func displaces(_ e: Element) -> Bool { lending && !left.isEmpty && left[ObjectIdentifier(e)] != nil }

    func forget(_ e: Element) {
        left[ObjectIdentifier(e)] = nil
        e.children.forEach(forget)
    }
}
