public struct LoomScalarTrack: Equatable, Sendable {
    public enum Property: Sendable { case opacity, rotation, strokeStart, strokeEnd }
    public enum Curve: Sendable { case linear, easeOut, easeInOut }
    public enum Values: Equatable, Sendable {
        case tween(Double, Double)
        case keyframes([Key])
    }

    public struct Key: Equatable, Sendable {
        public let at, value: Double

        public init(_ at: Double, _ value: Double) {
            self.at = at
            self.value = value
        }
    }

    public let property: Property
    public let values: Values
    public let duration: Double
    public let curve: Curve
    public let repeats: Bool

    public init(_ property: Property, _ values: Values, duration: Double, curve: Curve = .linear, repeats: Bool = false) {
        self.property = property
        self.values = values
        self.duration = duration
        self.curve = curve
        self.repeats = repeats
    }
}

public struct LoomAnimationTransaction: Sendable {
    public let targetTime: Double?

    public init(targetTime: Double? = nil) {
        self.targetTime = targetTime
    }

    public func elapsed(since start: Double, replica: Int = 0, delay: Double = 0) -> Double? {
        targetTime.map { $0 - start - Double(replica) * delay }
    }
}
