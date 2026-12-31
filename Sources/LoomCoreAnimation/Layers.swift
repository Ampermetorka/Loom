public struct LoomAnimationTransaction: Sendable {
    public let targetTime: Double?

    public init(targetTime: Double? = nil) {
        self.targetTime = targetTime
    }
}
