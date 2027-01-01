@_exported import Foundation

public struct LoomTransform: Hashable, Sendable {
    public var a: CGFloat
    public var b: CGFloat
    public var c: CGFloat
    public var d: CGFloat
    public var tx: CGFloat
    public var ty: CGFloat

    @inlinable public init(a: CGFloat, b: CGFloat, c: CGFloat, d: CGFloat, tx: CGFloat, ty: CGFloat) {
        self.a = a
        self.b = b
        self.c = c
        self.d = d
        self.tx = tx
        self.ty = ty
    }

    @inlinable public init() {
        self.init(a: 1, b: 0, c: 0, d: 1, tx: 0, ty: 0)
    }

    public static let identity = LoomTransform()

    @inlinable public init(translationX x: CGFloat, y: CGFloat) {
        self.init(a: 1, b: 0, c: 0, d: 1, tx: x, ty: y)
    }

    @inlinable public init(scaleX x: CGFloat, y: CGFloat) {
        self.init(a: x, b: 0, c: 0, d: y, tx: 0, ty: 0)
    }

    @inlinable public init(rotationAngle angle: CGFloat) {
        let sine = CGFloat(sin(Double(angle)))
        let cosine = CGFloat(cos(Double(angle)))
        self.init(a: cosine, b: sine, c: -sine, d: cosine, tx: 0, ty: 0)
    }

    @inlinable public var isIdentity: Bool { self == .identity }

    @inlinable public func concatenating(_ t: LoomTransform) -> LoomTransform {
        LoomTransform(
            a: a * t.a + b * t.c,
            b: a * t.b + b * t.d,
            c: c * t.a + d * t.c,
            d: c * t.b + d * t.d,
            tx: tx * t.a + ty * t.c + t.tx,
            ty: tx * t.b + ty * t.d + t.ty)
    }

    @inlinable public func translatedBy(x: CGFloat, y: CGFloat) -> LoomTransform {
        LoomTransform(translationX: x, y: y).concatenating(self)
    }

    @inlinable public func scaledBy(x: CGFloat, y: CGFloat) -> LoomTransform {
        LoomTransform(scaleX: x, y: y).concatenating(self)
    }

    @inlinable public func rotated(by angle: CGFloat) -> LoomTransform {
        LoomTransform(rotationAngle: angle).concatenating(self)
    }

    @inlinable public func inverted() -> LoomTransform {
        let determinant = a * d - b * c
        if !determinant.isNormal {
            let scale = max(abs(a), abs(b), abs(c), abs(d)).binade
            guard scale > 0, scale.isFinite else { return self }
            let aa = a / scale, bb = b / scale, cc = c / scale, dd = d / scale
            let det = aa * dd - bb * cc
            guard det != 0, det.isFinite else { return self }
            let ia = dd / det / scale, ib = -bb / det / scale
            let ic = -cc / det / scale, id = aa / det / scale
            return LoomTransform(a: ia, b: ib, c: ic, d: id,
                                 tx: -(ia * tx + ic * ty), ty: -(ib * tx + id * ty))
        }
        let ia = d / determinant, ib = -b / determinant
        let ic = -c / determinant, id = a / determinant
        func translation(_ numerator: CGFloat, _ first: CGFloat, _ second: CGFloat) -> CGFloat {
            if !numerator.isFinite && tx.isFinite && ty.isFinite {
                let result = -(first * tx + second * ty)
                if result.isFinite { return result }
            }
            return numerator / determinant
        }
        return LoomTransform(a: ia, b: ib, c: ic, d: id,
                             tx: translation(c * ty - d * tx, ia, ic), ty: translation(b * tx - a * ty, ib, id))
    }
}
