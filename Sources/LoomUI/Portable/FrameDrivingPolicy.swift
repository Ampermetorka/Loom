import Foundation

enum LoomFrameDrivingPolicy {
    static let defaultDivisor = 1

    static func canDeferToFrames(supportsOS: Bool, isVisible: Bool) -> Bool {
        supportsOS && isVisible
    }

    static func resolvedDivisor(_ divisor: Int?) -> Int {
        divisor ?? defaultDivisor
    }

    static func isVisible(playbackActive: Bool, clockVisible: Bool?, ignoresOcclusionVisible: @autoclosure () -> Bool) -> Bool {
        guard playbackActive else { return false }
        return clockVisible ?? ignoresOcclusionVisible()
    }
}
