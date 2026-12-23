import Foundation
import LoomCoreAnimation

public struct LoomContainerSwap: Equatable {
    public enum Move: Equatable {
        case fade, pushFromLeft, pushFromRight, moveInFromTop
    }

    public let move: Move
    public let duration: Double
    public let easesOut: Bool

    public init(_ transition: String, animation: Double, rightToLeft: Bool) {
        duration = transition == "flipOrFade" ? 0.2 : (animation > 0 ? animation : 0.18)
        easesOut = transition != "fadeWithDefaultTiming"
        switch transition {
        case "pushFromLeft": move = rightToLeft ? .pushFromRight : .pushFromLeft
        case "pushFromRight": move = rightToLeft ? .pushFromLeft : .pushFromRight
        case "moveInFromTop": move = .moveInFromTop
        default: move = .fade
        }
    }
}

public struct LoomChildSwap {
    public struct Pose: Equatable {
        public let x: Double
        public let y: Double
        public let opacity: Double
    }

    public struct Card: Equatable {
        public let showsOld: Bool
        public let degrees: Double
        public let scale: Double
        public let shade: Double
    }

    public static let perspective = 650.0

    public let flips: Bool
    private let move: LoomContainerSwap.Move
    private let timing: LoomAnimationTiming
    private let start: Double

    public init?(_ transition: String, animation: Double, rightToLeft: Bool, interruptsFlip: Bool, at time: Double) {
        guard !transition.isEmpty else { return nil }
        let swap = LoomContainerSwap(transition, animation: animation, rightToLeft: rightToLeft)
        flips = transition == "flip" || transition == "flipOrFade" && !interruptsFlip
        move = swap.move
        timing = LoomAnimationTiming(kind: .timing(flips || swap.easesOut ? "easeOut" : "linear"), duration: flips ? LoomCardFlipCurve.duration : swap.duration, delay: 0)
        start = time
    }

    public var fades: Bool { !flips && move == .fade }

    public func isRunning(at time: Double) -> Bool { time < start + timing.duration }

    public func card(at time: Double) -> Card? {
        guard flips else { return nil }
        let progress = timing.progress(at: time - start), showsOld = progress < 0.5
        let angles = LoomCardFlipCurve.faceRotationAngles(isOutgoing: showsOld)
        return Card(showsOld: showsOld, degrees: (angles.from + (angles.to - angles.from) * progress) * 180 / .pi,
                    scale: LoomCardFlipCurve.scale(at: progress), shade: LoomCardFlipCurve.shade(at: progress))
    }

    public func poses(at time: Double) -> (old: Pose, new: Pose) {
        let progress = timing.progress(at: time - start), left = 1 - progress
        switch move {
        case .fade: return (Pose(x: 0, y: 0, opacity: left), Pose(x: 0, y: 0, opacity: progress))
        case .pushFromLeft: return (Pose(x: progress, y: 0, opacity: 1), Pose(x: -left, y: 0, opacity: 1))
        case .pushFromRight: return (Pose(x: -progress, y: 0, opacity: 1), Pose(x: left, y: 0, opacity: 1))
        case .moveInFromTop: return (Pose(x: 0, y: 0, opacity: 1), Pose(x: 0, y: -left, opacity: 1))
        }
    }
}
