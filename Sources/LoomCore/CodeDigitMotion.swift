import Foundation
import LoomGeometry

public struct LoomCodeDigitMotion {
    public struct Pose: Equatable {
        public let rise: Double
        public let scale: Double
        public let opacity: Double
    }

    public static let ease = LoomCurve(kind: .timing("easeOut"), duration: 0.2, delay: 0)
    public static let spring = LoomCurve(kind: .spring(mass: 5, stiffness: 900, damping: 88), duration: 0.2, delay: 0)
    private static let top: CGFloat = 7, rise: CGFloat = 5, smallest: CGFloat = 0.1, least: CGFloat = 0.01
    private static let growth = LoomSpringCurve(mass: 5, stiffness: 900, damping: 88, settlingIn: spring.duration)

    public let frame: CGRect
    private let pivot: PixelPivot

    public init(size: CGSize, scale: CGFloat) {
        frame = CGRect(x: ((LoomCodeCells.side - size.width) / 2).rounded(), y: Self.top, width: size.width, height: size.height)
        pivot = PixelPivot(size: size, scale: scale)
    }

    public var start: CGPoint { CGPoint(x: frame.minX, y: frame.minY + Self.rise) }
    public var small: LoomTransform3D { pivot.scaled(Self.smallest) }
    public var full: LoomTransform3D { pivot.scaled(1) }
    public var gone: LoomTransform3D { pivot.scaled(Self.least) }

    public static func springSpeed(settling: Double) -> Float { Float(settling / spring.duration) }

    public static func entering(at elapsed: Double) -> Pose {
        guard elapsed < ease.duration else { return Pose(rise: 0, scale: 1, opacity: 1) }
        let shown = ease.progress(at: elapsed), left = growth.remaining(at: max(0, elapsed))
        return Pose(rise: Double(rise) * (1 - shown), scale: 1 - Double(1 - smallest) * left, opacity: shown)
    }

    public static func leaving(at elapsed: Double, from opacity: Double = 1) -> Pose {
        let gone = ease.progress(at: elapsed)
        return Pose(rise: 0, scale: 1 - Double(1 - least) * gone, opacity: opacity * (1 - gone))
    }
}
