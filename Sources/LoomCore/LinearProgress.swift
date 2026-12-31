import Foundation

public struct LoomLinearOptions: Equatable {
    public enum Align { case bottom, center, top }

    public var align: Align = .bottom
    public var live = true
    public var scrubUsesControlWidth = false

    public init(_ v: Value) {
        guard case let .record(r) = v else { return }
        for (k, value) in r {
            switch k {
            case "align":
                switch value.text {
                case "center": align = .center
                case "top": align = .top
                default: align = .bottom
                }
            case "live": live = value.isTruthy
            case "scrubUsesControlWidth": scrubUsesControlWidth = value.isTruthy
            default: break
            }
        }
    }
}

public struct LoomLinearGeometry {
    public var options = LoomLinearOptions(.null)
    public var height: CGFloat = 4
    public var insets = Insets()

    public init() {}

    public static func floor(_ v: CGFloat, _ scale: CGFloat) -> CGFloat {
        let s = max(1, scale)
        return (v * s).rounded(.down) / s
    }

    public func container(in bounds: CGRect, scale: CGFloat) -> CGRect {
        let w = bounds.width - insets.leading - insets.trailing
        switch options.align {
        case .bottom: return CGRect(x: insets.leading, y: bounds.height - height, width: w, height: height)
        case .top: return CGRect(x: insets.leading, y: 0, width: w, height: height)
        case .center: return CGRect(x: insets.leading, y: Self.floor((bounds.height - height) / 2, scale), width: w, height: height)
        }
    }

    public func fraction(atX x: CGFloat, bounds: CGRect, scale: CGFloat) -> CGFloat {
        let c = container(in: bounds, scale: scale)
        guard c.width > 0 else { return 0 }
        return min(max(max(x - c.minX, 0) / c.width, 0), 1)
    }
}
