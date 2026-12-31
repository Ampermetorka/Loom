import Foundation

public enum LoomInactivePausePolicy {
    public static func repeatsForever(repeatCount: Float, repeatDuration: Double) -> Bool {
        repeatCount == .infinity || repeatDuration == .infinity || repeatCount >= 1_000
    }

    public static func isStalledAnimation(repeatsForever: Bool, isRemovedOnCompletion: Bool, key: String) -> Bool {
        !repeatsForever && (isRemovedOnCompletion || key.hasPrefix("appear") || key.hasPrefix("retire"))
    }

    public static func restoredSpeed(_ stored: Float?) -> Float {
        let speed = stored ?? 1
        return speed == 0 ? 1 : speed
    }

    public static func resumedBeginTime(now: Double, pausedOffset: Double, speed: Float) -> Double {
        now - pausedOffset / Double(speed)
    }
}

public struct LoomPausedLoop {
    private var begin = 0.0
    private var offset: Double?

    public init() {}

    public var isPaused: Bool { offset != nil }

    public mutating func follow(_ pauses: Bool, at now: Double) {
        switch (pauses, offset) {
        case (true, nil): offset = now - begin
        case let (false, paused?): (begin, offset) = (LoomInactivePausePolicy.resumedBeginTime(now: now, pausedOffset: paused, speed: 1), nil)
        default: break
        }
    }

    public func time(at now: Double) -> Double { offset ?? now - begin }
}
