import CLoomBridge
import Foundation
import LoomCore
@_exported import enum LoomCore.LoomGlideFollow
@_exported import struct LoomCore.LoomRowMotionPlan
@_exported import struct LoomCore.LoomRowMotionPolicy
@_exported import enum LoomCore.LoomRowMotionRuntimePlan

public enum LoomScrollElasticity { case automatic, none }

public enum LoomLayerScrolling {
    @_spi(LoomTools) public static func wheelDistance(_ event: LoomInputEvent, strip: Element? = nil) -> CGFloat {
        let x = event.scrollingDeltaX, y = event.scrollingDeltaY, precise = event.hasPreciseScrollingDeltas
        guard let s = strip else { return -(precise ? y : y * 24) }
        let plain = s.rightToLeft && !s.isPager ? y : -y
        if !precise && abs(y) >= abs(x) && s.style.stripPassesWheel && y != 0
            && min(s.furthestScrollOffset, max(0, s.scrollPosition + plain)) != s.scrollPosition { return plain * 12 }
        if s.style.stripWheel || s.isPager || y == 0 { return -(precise ? x : x * 12) }
        return precise ? -y : plain * 12
    }
}

enum LoomScrollCourse {
    case drag(from: CGFloat, velocity: CGFloat)
    case glide(LoomGlidePlan)

    func speed(at now: TimeInterval) -> CGFloat {
        switch self {
        case let .drag(_, velocity): return abs(velocity)
        case let .glide(plan): return plan.speed(at: now)
        }
    }

    func stay(from top: CGFloat, to bottom: CGFloat, in clipHeight: CGFloat, at now: TimeInterval) -> TimeInterval {
        switch self {
        case let .drag(from, velocity): return loom_course_time(0, from, velocity, top, bottom, clipHeight, now)
        case let .glide(plan): return plan.stay(top, bottom, clipHeight, now) ?? .infinity
        }
    }
}
