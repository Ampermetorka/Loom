import CLoomBridge
import Foundation

enum LoomScrollFlightTiming {
    struct CriticalSpring: Equatable {
        let mass: CGFloat, stiffness: CGFloat, damping: CGFloat, initialVelocity: CGFloat
    }

    static func pinTrack(from: CGFloat, begin: TimeInterval, end: TimeInterval, progress: (TimeInterval) -> Double) -> (times: [TimeInterval], offsets: [CGFloat]) {
        let span = end - begin
        let steps = loom_pin_steps(span)
        let times = (0 ... steps).map { loom_pin_time(begin, span, $0, steps) }
        return (times, times.map { CGFloat(loom_pin_offset(from, progress($0 - begin))) })
    }

    static func criticalSpring(duration: Double) -> CriticalSpring {
        let spring = loom_scroll_spring(duration)
        return CriticalSpring(mass: 1, stiffness: spring.x, damping: spring.y, initialVelocity: 0)
    }
}
