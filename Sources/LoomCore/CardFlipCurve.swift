import Foundation
import LoomGeometry

public enum LoomCardFlipCurve {
    public static let duration: Double = 0.4
    public static let minimumScale: Double = 0.9
    public static let maximumShade: Double = 0.55

    public static func shade(at fraction: Double) -> Double {
        sin(fraction * .pi) * maximumShade
    }

    public static func scale(at fraction: Double) -> Double {
        1 - sin(fraction * .pi) * (1 - minimumScale)
    }

    public static func faceRotationAngles(isOutgoing: Bool) -> (from: Double, to: Double) {
        isOutgoing ? (0, .pi) : (-.pi, 0)
    }
}
