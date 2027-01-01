import Foundation

public struct LoomMotionLimits: Equatable {
    public let duration: Double
    public let repeats: Float

    public init(duration: Double, repeats: Float) {
        self.duration = duration
        self.repeats = repeats
    }

    public static let untrusted = LoomMotionLimits(duration: 10, repeats: 100)
    public static let trusted = LoomMotionLimits(duration: 600, repeats: .infinity)

    public static func of(_ trust: LoomTrust) -> LoomMotionLimits { trust == .untrusted ? untrusted : trusted }

    public func limited(_ frames: LoomKeyframes) -> LoomKeyframes {
        var limited = frames
        limited.duration = min(frames.duration, duration)
        limited.delay = min(frames.delay, duration)
        limited.settle = min(frames.settle, duration)
        limited.repeatCount = min(frames.repeatCount, repeats)
        return limited
    }
}

public struct LoomLimits: Equatable {
    public let particles: Float
    public let blur: CGFloat
    public let duration: Double
    public let repeats: Float

    public static func of(_ trust: LoomTrust) -> LoomLimits {
        let motion = LoomMotionLimits.of(trust)
        return LoomLimits(particles: trust == .untrusted ? 300 : 5000, blur: trust.blurLimit, duration: motion.duration, repeats: motion.repeats)
    }
}
