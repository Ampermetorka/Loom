import Foundation
import LoomGeometry

public struct LoomFlightDrop {
    public var scale: CGFloat, duration: Double, fadeDuration: Double, spring: Bool

    public init(scale: CGFloat = 1, duration: Double = 0.15, fadeDuration: Double? = nil, spring: Bool = false) {
        (self.scale, self.duration, self.fadeDuration, self.spring) = (scale, max(0.01, duration), max(0.01, fadeDuration ?? duration), spring)
    }

    public static let fade = LoomFlightDrop()

    public static func shrink(to scale: CGFloat, duration: Double, fadeDuration: Double) -> LoomFlightDrop {
        LoomFlightDrop(scale: scale, duration: duration, fadeDuration: fadeDuration, spring: true)
    }
    package struct Track: Equatable {
        package let keyPath: String, to: CGFloat, curve: LoomCurve
    }

    private var curveKind: LoomCurve.Kind { spring ? .spring(mass: 3, stiffness: 1000, damping: 500, springDuration: 0.5) : .timing("easeInOut") }

    package var tracks: [Track] {
        let fade = Track(keyPath: "opacity", to: 0, curve: LoomCurve(kind: curveKind, duration: fadeDuration, delay: 0))
        return scale == 1 ? [fade] : [fade, Track(keyPath: "transform.scale", to: scale, curve: LoomCurve(kind: curveKind, duration: duration, delay: 0))]
    }

    public var span: Double { max(max(0.01, duration), max(0.01, fadeDuration)) }

    public func look(at elapsed: Double) -> (opacity: Double, scale: Double) {
        guard elapsed.isFinite else { return (0, 0) }
        let fade = LoomCurve(kind: curveKind, duration: max(0.01, fadeDuration), delay: 0).progress(at: elapsed)
        let zoom = scale != 1 ? max(0, 1 + (scale - 1) * LoomCurve(kind: curveKind, duration: max(0.01, duration), delay: 0).progress(at: elapsed)) : 1
        return (min(1, max(0, 1 - fade)), zoom)
    }
}

extension Element {
    public var layoutFrameInRoot: CGRect { frameInRoot(from: frame, countsPins: false) }

    package func frameInRoot(from start: CGRect, countsPins: Bool = true, pose: (Element) -> CGAffineTransform? = { _ in nil }) -> CGRect {
        var r = start
        var child = self
        while let x = child.parent {
            if countsPins, let shift = x.pinnedShift(of: child) { r.origin.y += shift }
            child = x
            if !x.kind.isTransparent {
                r.origin.x += x.frame.minX - (x.kind.isScroll ? x.scrollOffset.x : 0)
                r.origin.y += x.frame.minY - (x.kind.isScroll ? x.scrollOffset.y : 0)
                if let t = pose(x) { r = r.applying(t) }
            }
        }
        return r
    }
}
