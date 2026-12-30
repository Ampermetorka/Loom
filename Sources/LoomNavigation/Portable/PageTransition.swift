import CLoomBridge
import Foundation
import LoomCore

public struct LoomPageMetrics: Equatable {
    public var keepLeft: CGFloat, keepIn: Bool, insetLeft: CGFloat, fullSlide: Bool, opaque: Bool
    package var route: LoomRouteInput { .init(keep: keepLeft, inset: insetLeft, full: fullSlide) }

    public init(keepLeft: CGFloat = 0, keepIn: Bool = false, insetLeft: CGFloat = 0, fullSlide: Bool = false, opaque: Bool = true) {
        (self.keepLeft, self.keepIn, self.insetLeft, self.fullSlide, self.opaque) = (keepLeft, keepIn, insetLeft, fullSlide, opaque)
    }
}

public struct LoomPage<View> {
    public let view: View, backdrop: View
    public var metrics: LoomPageMetrics
    public var opaque: Bool { metrics.opaque }

    public init(view: View, backdrop: View, opaque: Bool) {
        (self.view, self.backdrop, metrics) = (view, backdrop, LoomPageMetrics(opaque: opaque))
    }
}

extension LoomPage where View: LoomHost {
    var hosted: LoomPage<LoomHost> {
        var page = LoomPage<LoomHost>(view: view, backdrop: backdrop, opaque: opaque)
        page.metrics = metrics
        return page
    }
}

public struct LoomStageGeometry: Equatable {
    public var width: CGFloat, exitX: CGFloat, slotLeading: CGFloat, slotTrailing: CGFloat
    package var input: LoomStageInput { .init(width: width, exitX: exitX, leading: slotLeading, trailing: slotTrailing, depth: NavigationLayout.depth) }

    public init(width: CGFloat, exitX: CGFloat? = nil, slotLeading: CGFloat = 0, slotTrailing: CGFloat = 0) {
        (self.width, self.exitX, self.slotLeading, self.slotTrailing) = (width, exitX ?? width, slotLeading, slotTrailing)
    }

    public var slotWidth: CGFloat { loom_route_width(input) }

    public func scaled(_ base: TimeInterval) -> TimeInterval {
        loom_route_duration(input, base)
    }
}

struct LoomPageFrameChange: Equatable {
    enum Step: UInt8, Equatable { case keep, place, animate }

    let slidesFrom: CGFloat?, growsFrom: CGRect?

    static func step(from current: CGRect, to target: CGRect, animated: Bool, hasLayer: Bool) -> Step {
        Step(rawValue: loom_nav_step(.init(current), .init(target), animated, hasLayer)) ?? .keep
    }

    init(shownY: CGFloat, shownBounds: CGRect, placedY: CGFloat, placedBounds: CGRect) {
        let change = loom_nav_resize(shownY, .init(shownBounds), placedY, .init(placedBounds))
        slidesFrom = change & 1 == 0 ? nil : shownY
        growsFrom = change & 2 == 0 ? nil : shownBounds
    }
}
