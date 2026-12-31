public struct LoomAnimationTimingTrack: Equatable, Sendable {
    public let repeatCount: Double
    public let repeatDuration: Double
    public let autoreverses: Bool
    public let speed: Double
    public let startTime: Double?
    public let duration: Double

    public init(repeatCount: Double, repeatDuration: Double, autoreverses: Bool, speed: Double, startTime: Double?, duration: Double) {
        self.repeatCount = repeatCount
        self.repeatDuration = repeatDuration
        self.autoreverses = autoreverses
        self.speed = speed
        self.startTime = startTime
        self.duration = duration
    }

    package static func end(of tracks: [LoomAnimationTimingTrack], now: Double) -> Double? {
        var end = now
        for track in tracks {
            guard track.repeatCount == 0, track.repeatDuration == 0, !track.autoreverses, track.speed > 0 else { return nil }
            end = max(end, (track.startTime ?? now) + track.duration / track.speed)
        }
        return end
    }
}
