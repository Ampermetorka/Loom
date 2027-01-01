import Foundation

public struct LoomLimits: Equatable {
    public let particles: Float
    public let blur: CGFloat
    public let duration: Double
    public let repeats: Float

    public static let untrusted = LoomLimits(particles: 300, blur: LoomTrust.untrusted.blurLimit, duration: 10, repeats: 100)
    public static let trusted = LoomLimits(particles: 5000, blur: LoomTrust.app.blurLimit, duration: 600, repeats: .infinity)

    public static func of(_ trust: LoomTrust) -> LoomLimits { trust == .untrusted ? untrusted : trusted }
}

extension LoomKeyframeMirrorOptions {
    package func limited(_ frames: LoomKeyframes) -> LoomKeyframes {
        var limited = frames
        limited.duration = min(frames.duration, maximumDuration)
        limited.delay = min(frames.delay, maximumDuration)
        limited.settle = min(frames.settle, maximumDuration)
        limited.repeatCount = min(frames.repeatCount, maximumRepeats)
        return limited
    }
}
