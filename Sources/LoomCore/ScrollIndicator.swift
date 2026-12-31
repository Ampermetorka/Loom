import Foundation

public enum LoomScrollIndicator {
    public struct Style: Equatable {
        public var width: CGFloat, radius: CGFloat, inset: CGFloat, day: LoomColor?, night: LoomColor?
        public var top: CGFloat?, bottom: CGFloat?, hoverWidth: CGFloat?, hold: TimeInterval?, fade: TimeInterval?

        public init(width: CGFloat, radius: CGFloat, inset: CGFloat, day: LoomColor?, night: LoomColor?,
                    top: CGFloat? = nil, bottom: CGFloat? = nil, hoverWidth: CGFloat? = nil, hold: TimeInterval? = nil, fade: TimeInterval? = nil) {
            (self.width, self.radius, self.inset, self.day, self.night) = (width, radius, inset, day, night)
            (self.top, self.bottom, self.hoverWidth, self.hold, self.fade) = (top, bottom, hoverWidth, hold, fade)
        }
    }

    public static var style: Style?

    public static func color(dark: Bool, style: Style?) -> LoomColor? { dark ? style?.night : style?.day }
    public static func holdTime(style: Style?) -> TimeInterval { style?.hold ?? LoomScroller.hold }
    public static func fadeTime(style: Style?) -> TimeInterval { style?.fade ?? LoomScroller.fade }

    package static func pageStyle(dark: Bool) -> Value? {
        style.map { style in
            let tint = color(dark: dark, style: style)?.srgbComponents.map { Value.list([$0.x, $0.y, $0.z, $0.w].map(Value.double)) }
            let geometry: [CGFloat?] = [style.width, style.hoverWidth, style.inset, style.radius, style.top, style.bottom]
            return .list(geometry.map { $0.map { Value.double(Double($0)) } ?? .null } + [.double(holdTime(style: style)), .double(fadeTime(style: style)), tint ?? .null])
        }
    }
}
