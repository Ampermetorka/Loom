import Foundation

#if !canImport(CoreGraphics)
public typealias CGAffineTransform = LoomTransform

public struct CGVector: Equatable, Hashable, Sendable {
    public var dx: CGFloat
    public var dy: CGFloat

    @inlinable public init() { self.init(dx: 0, dy: 0) }
    @inlinable public init(dx: CGFloat, dy: CGFloat) { (self.dx, self.dy) = (dx, dy) }
    @inlinable public init(dx: Int, dy: Int) { self.init(dx: CGFloat(dx), dy: CGFloat(dy)) }
    @inlinable public init(dx: Double, dy: Double) { self.init(dx: CGFloat(dx), dy: CGFloat(dy)) }

    public static let zero = CGVector()
}

public extension CGPoint {
    @inlinable func applying(_ t: LoomTransform) -> CGPoint {
        CGPoint(x: t.a * x + t.c * y + t.tx, y: t.b * x + t.d * y + t.ty)
    }
}

public extension CGSize {
    @inlinable func applying(_ t: LoomTransform) -> CGSize {
        CGSize(width: t.a * width + t.c * height, height: t.b * width + t.d * height)
    }
}

public extension CGRect {
    @inlinable func applying(_ t: LoomTransform) -> CGRect {
        if t.isIdentity || isNull { return self }
        let a = origin.applying(t)
        let b = CGPoint(x: origin.x + size.width, y: origin.y).applying(t)
        let c = CGPoint(x: origin.x, y: origin.y + size.height).applying(t)
        let d = CGPoint(x: origin.x + size.width, y: origin.y + size.height).applying(t)
        let left = min(a.x, b.x, c.x, d.x)
        let top = min(a.y, b.y, c.y, d.y)
        return CGRect(x: left, y: top, width: max(a.x, b.x, c.x, d.x) - left, height: max(a.y, b.y, c.y, d.y) - top)
    }
}
#endif
