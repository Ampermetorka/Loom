import CLoomBridge
import Foundation

public struct LoomMenuMotion: Equatable {
    public var show: Double?, hide: Double?

    package let reveal: LoomMenuReveal

    public init(show: Double?, hide: Double?, reveal: Value? = nil) {
        (self.show, self.hide) = (show.map { max(0, $0) }, hide.map { max(0, $0) })
        self.reveal = LoomMenuReveal(reveal)
    }
}

extension LoomBubbleFrame: @retroactive Equatable {
    public static func == (lhs: Self, rhs: Self) -> Bool {
        (lhs.fraction, lhs.scale, lhs.opacity, lhs.radius) == (rhs.fraction, rhs.scale, rhs.opacity, rhs.radius)
    }
}

public struct LoomMenuBubble {
    public typealias Frame = LoomBubbleFrame

    public static let appearScale: CGFloat = 0.42, fadeDuration = 0.2
    package static let fadeStart = 0.1

    package let frames: [Frame], morphsCorner: Bool

    package init(fromScale: CGFloat, restingRadius: CGFloat, size: CGSize) {
        var frames = [Frame]()
        while case let count = loom_bubble_frames(fromScale, restingRadius, size.width, size.height, &frames, frames.count), count > frames.count {
            frames = .init(repeating: .init(), count: count)
        }
        (self.frames, morphsCorner) = (frames, frames.contains { $0.radius > restingRadius })
    }

    public static func pose(opened: Double?, closed: Double?, at time: Double, still: Bool, restingRadius: CGFloat, size: CGSize) -> (scale: Double, opacity: Double, radius: Double, isMoving: Bool)? {
        let pose = loom_menu_pose(opened ?? .nan, closed ?? .nan, time, still, restingRadius, size.width, size.height)
        return pose.fraction < 0 ? nil : (pose.scale, pose.opacity, pose.radius, pose.fraction > 0)
    }

    package static let duration = loom_bubble_duration()
}

package struct LoomMenuReveal: Equatable {
    private let samples: [Double]
    package let band: Double

    package init(_ reveal: Value?) {
        if case let .record(plan)? = reveal, case let .list(frames)? = plan["frames"], let height = plan["band"]?.asFiniteDouble {
            let values = frames.flatMap { frame -> [Double] in
                guard case let .list(row) = frame, row.count == 4 else { return [] }
                return row.compactMap(\.asFiniteDouble)
            }
            if values.count == frames.count * 4, loom_menu_reveal_valid(values, values.count, height) {
                (samples, band) = (values, height)
                return
            }
        }
        (samples, band) = ([], 0)
    }

    package struct Plan {
        package let fractions: [Double], rects: [CGRect], opacities: [Double]
        package let fade: (starts: [CGPoint], ends: [CGPoint])?
    }

    package func plan(anchor: CGPoint, shape: CGRect, duration: Double) -> Plan? {
        guard duration > 0, shape.width > 0, shape.height > 0 else { return nil }
        var frames = [LoomMenuRevealFrame]()
        while case let count = loom_menu_reveal(anchor.x, anchor.y, .init(shape), duration, samples, samples.count, band, &frames, frames.count), count > frames.count {
            frames = .init(repeating: .init(), count: count)
        }
        return Plan(fractions: frames.map(\.fraction), rects: frames.map(\.rect.tokenRect), opacities: frames.map(\.opacity),
                    fade: band > 0 ? (frames.map { CGPoint(x: 0.5, y: $0.fadeStart) }, frames.map { CGPoint(x: 0.5, y: $0.fadeEnd) }) : nil)
    }
}
