import Foundation

public enum LoomShakeMotion {
    public static let distance = 3.0
    public static let step = 0.04
    public static let repeats = 4
    public static var duration: Double { step * 2 * Double(repeats) }

    public static func offset(at elapsed: Double) -> Double {
        guard elapsed >= 0, elapsed < duration else { return 0 }
        let phase = (elapsed / step).truncatingRemainder(dividingBy: 2)
        return distance * (phase < 1 ? phase * 2 - 1 : 3 - phase * 2)
    }
}
