import Foundation

public enum LoomEntranceTrack {
    public enum Easing {
        case out, side
    }

    public enum Motion: Equatable {
        case spring(Spring, seconds: Double?)
        case timed(Double, Easing)
        case curve(LoomCurve)

        public func curve(side: LoomTiming) -> LoomCurve {
            switch self {
            case let .curve(own):
                return own
            case let .timed(seconds, easing):
                switch easing {
                case .out: return .timed(.named("easeOut"), duration: seconds, delay: 0)
                case .side: return .timed(side, duration: seconds, delay: 0)
                }
            case let .spring(spring, seconds):
                let length = spring.length ?? spring.settling
                return LoomCurve(kind: .spring(mass: spring.mass, stiffness: spring.stiffness, damping: spring.damping, springDuration: length), duration: seconds ?? length, delay: 0)
            }
        }
    }

    public struct Spring: Equatable {
        public let mass: CGFloat
        public let stiffness: CGFloat
        public let damping: CGFloat
        public var length: Double?

        public static let soft = Spring(mass: 3, stiffness: 1000, damping: 500, length: 0.5)
        public static let stiff = Spring(mass: 5, stiffness: 900, damping: 88)

        var settling: Double { LoomSpringCurve.settling(mass: mass, stiffness: stiffness, damping: damping) }
    }
}
