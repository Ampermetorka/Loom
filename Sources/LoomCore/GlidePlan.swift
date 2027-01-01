import CLoomBridge
import LoomBridge
import Foundation
import LoomGeometry

package let loomRustControls = true

package struct LoomGlidePlan {
    package static let replayFramePeriod: TimeInterval = 1.0 / 120

    package let anchorTime: TimeInterval, finish: TimeInterval, rest: CGFloat, bounceTime: TimeInterval?
    package let anchor: CGFloat
    let initialVelocity: Double
    private let rust: LoomBridgeObject?

    package init(at time: TimeInterval, from anchor: CGFloat, velocity v: CGFloat, maxY: CGFloat, clipHeight: CGFloat, bounceTop: Bool, bounceBottom: Bool, scale: CGFloat, frames: (phase: TimeInterval, period: TimeInterval)? = nil) {
        let frames = frames ?? (time, Self.replayFramePeriod), scale = max(1, scale)
        let result = loom_glide_new(time, anchor, v, .init(limit: maxY, length: clipHeight, top: bounceTop, bottom: bounceBottom), scale, frames.phase, frames.period)
        self.init(time, result)
    }

    private init(_ time: Double, _ result: LoomGlideResult) {
        anchorTime = time
        rust = try? LoomBridgeObject(result.plan)
        (anchor, initialVelocity, finish, rest) = (result.anchor, result.velocity, result.finish, result.rest)
        bounceTime = result.bounce.isNaN ? nil : result.bounce
    }

    package func speed(at t: TimeInterval) -> CGFloat {
        rust?.use { loom_glide_sample($0, t).speed } ?? 0
    }

    package func offset(at t: TimeInterval) -> CGFloat {
        rust?.use { loom_glide_sample($0, t).offset } ?? rest
    }

    package func stay(_ top: CGFloat, _ bottom: CGFloat, _ height: CGFloat, _ now: Double) -> Double? {
        rust?.use { loom_course_time($0, 0, 0, top, bottom, height, now) }
    }
}
