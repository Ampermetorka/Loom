import CLoomBridge
import Foundation
import LoomGeometry

public struct OverlayEffectPlan: Equatable {
    public struct Flight: Equatable {
        public let from: CGPoint
        public let to: CGPoint
        public let elevation: CGFloat
        public let scale: Double

        public init(from: CGPoint, to: CGPoint, elevation: CGFloat, scale: Double) { (self.from, self.to, self.elevation, self.scale) = (from, to, elevation, scale) }

        public func pose(at progress: Double) -> (center: CGPoint, scale: CGFloat) {
            let place = progress * 9, leg = place >= 8 ? 8 : place > 0 ? Int(place) : 0, along = place - Double(leg)
            let a = LoomParabola.point(from: from, to: to, elevation: elevation, at: Double(leg) / 9)
            let b = LoomParabola.point(from: from, to: to, elevation: elevation, at: Double(leg + 1) / 9)
            return (CGPoint(x: a.x + (b.x - a.x) * along, y: a.y + (b.y - a.y) * along), CGFloat(1 + (scale - 1) * (1 - abs(progress * 2 - 1))))
        }
    }

    public let frame: CGRect
    public let duration: Double
    public let flight: Flight?

    private init?(_ start: CGRect?, _ target: CGRect, _ options: LoomOverlayOptions, _ rtl: Bool) {
        let p = loom_overlay_plan(options.bytes, options.bytes.count, LoomControlRect(start ?? .zero), LoomControlRect(target), start != nil, rtl)
        guard p.frame.width > 0 else { return nil }
        frame = p.frame.overlayRect
        duration = p.duration
        let f = p.flight
        flight = start.map { _ in Flight(from: CGPoint(x: f.ax, y: f.ay), to: CGPoint(x: f.bx, y: f.by), elevation: CGFloat(f.elevation), scale: f.scale) }
    }

    public static func play(at target: CGRect, _ options: LoomOverlayOptions, rightToLeft: Bool) -> OverlayEffectPlan? {
        OverlayEffectPlan(nil, target, options, rightToLeft)
    }

    public static func fly(from start: CGRect, to target: CGRect, _ options: LoomOverlayOptions) -> OverlayEffectPlan? {
        OverlayEffectPlan(start, target, options, false)
    }

    public static func limit(for trust: LoomTrust) -> Int { trust == .app ? 64 : 8 }
}

private extension LoomControlRect {
    var overlayRect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}
