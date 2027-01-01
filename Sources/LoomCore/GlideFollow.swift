import Foundation

package struct LoomGlideTrail: Equatable {
    package enum Step: Equatable {
        case stop, keep
        case shift(CGFloat, LoomGlideTrail)
        case install(LoomGlideTrail)
    }

    package let times: [TimeInterval], positions: [CGFloat], base: CGFloat, begin: TimeInterval, span: TimeInterval

    package var keyTimes: [Double] { times.map { ($0 - times[0]) / span } }

    package func matches(_ times: [TimeInterval], _ values: [CGFloat], base: CGFloat) -> Bool {
        guard times.count == self.times.count, values.count == positions.count else { return false }
        return times.indices.allSatisfy { !(abs(times[$0] - self.times[$0]) > 0.000001 || abs(values[$0] + base - positions[$0]) > 0.001) }
    }

    package static func step(from current: LoomGlideTrail?, times: [TimeInterval], values: [CGFloat], base: CGFloat, begin: (TimeInterval) -> TimeInterval) -> Step {
        guard let first = times.first, let last = times.last, values.contains(where: { abs($0) > 0.01 }) else { return .stop }
        if let current, current.matches(times, values, base: base) {
            let shift = current.base - base
            return shift == 0 ? .keep : .shift(shift, current)
        }
        return .install(LoomGlideTrail(times: times, positions: values.map { $0 + base }, base: base, begin: begin(first), span: max(last - first, 1.0 / 240.0)))
    }
}
