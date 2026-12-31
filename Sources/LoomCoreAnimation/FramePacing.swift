public enum LoomFrameRateMode: Equatable {
    case auto
    case native
    case fixed(Double)

    public init?(setting: String?) {
        guard let setting = setting?.lowercased() else { return nil }
        switch setting {
        case "auto": self = .auto
        case "native", "max": self = .native
        default:
            guard let rate = Double(setting), rate.isFinite, rate > 0 else { return nil }
            self = rate >= 120 ? .native : .fixed(rate)
        }
    }
}

public struct LoomFrameSample {
    public let timestamp: Double
    public let target: Double
    public let start: Double
    public let end: Double
    public let nativeRate: Double
    public let divisor: Int
    public var reason = "none"
    public var missedFrames = 0
    public var overrunFrames = 0
    public var overdueFrames = 0
    public var hotFrames = 0
    public var paced = false
    public var capped = false

    public init(timestamp: Double, target: Double, start: Double, end: Double, nativeRate: Double, divisor: Int) {
        self.timestamp = timestamp
        self.target = target
        self.start = start
        self.end = end
        self.nativeRate = nativeRate
        self.divisor = divisor
    }
}
