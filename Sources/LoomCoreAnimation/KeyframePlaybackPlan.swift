public struct LoomKeyframePlaybackTarget<Layer> {
    public let carrier: String
    public let layer: Layer?
    public let flippedParent: Bool
    public let holdsLastFrame: Bool

    public static func play(_ carrier: String, on layer: Layer?, flippedParent: Bool = true) -> LoomKeyframePlaybackTarget {
        LoomKeyframePlaybackTarget(carrier: carrier, layer: layer, flippedParent: flippedParent, holdsLastFrame: false)
    }

    public static func hold(_ carrier: String, on layer: Layer?, flippedParent: Bool = true) -> LoomKeyframePlaybackTarget {
        LoomKeyframePlaybackTarget(carrier: carrier, layer: layer, flippedParent: flippedParent, holdsLastFrame: true)
    }
}
