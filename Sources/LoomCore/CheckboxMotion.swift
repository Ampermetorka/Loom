import Foundation

public enum LoomCheckboxMotionPlan {
    public static let fadeDuration: TimeInterval = 0.2
    public static let scaleDuration: TimeInterval = 0.3
    public static let hiddenScale: CGFloat = 0.2
    public static let fadeCurve = LoomCurve(kind: .timing("easeOut"), duration: fadeDuration, delay: 0)

    public static func isMoving(isOn: Bool, elapsed: Double) -> Bool {
        elapsed < (isOn ? scaleDuration : fadeDuration)
    }

    public static func pose(
        from: (opacity: Double, scale: Double),
        isOn: Bool,
        elapsed: Double,
        spring: LoomSpringCurve
    ) -> (opacity: Double, scale: Double) {
        let clamped = max(0, elapsed)
        let targetOpacity = isOn ? 1.0 : 0.0
        let targetScale = isOn ? 1.0 : Double(hiddenScale)
        let left = clamped < scaleDuration ? spring.remaining(at: clamped) : 0
        return (
            from.opacity + (targetOpacity - from.opacity) * fadeCurve.progress(at: clamped),
            targetScale + (from.scale - targetScale) * left
        )
    }
}
