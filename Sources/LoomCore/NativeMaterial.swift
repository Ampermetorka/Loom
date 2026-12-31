import Foundation

public enum LoomMaterialKind: String, CaseIterable, Equatable, Sendable {
    case window
    case hudWindow
    case titlebar
    case popover
    case light
    case dark
    case ultraDark
    case menu
    case selection

    public var isFull: Bool {
        switch self {
        case .light, .dark, .ultraDark, .menu, .selection: return true
        case .window, .hudWindow, .titlebar, .popover: return false
        }
    }
}

public enum LoomMaterialRule {
    public static let standardTintAlpha: CGFloat = 0.2
    public static let maxBlurRadius: Double = 200

    public static func isDark(_ appearance: String?, themeDark: Bool) -> Bool {
        switch appearance {
        case "dark": return true
        case "light": return false
        default: return themeDark
        }
    }

    public static func clampedBlur(_ value: Double?, fallback: Double, limit: Double = maxBlurRadius) -> Double {
        min(limit, max(0, value ?? fallback))
    }
}

public struct LoomBackdropPlan: Equatable {
    public let blur: CGFloat
    public let saturation: CGFloat
    public let brightness: CGFloat

    public init?(_ value: Value, limit: CGFloat) {
        guard value != .null else { return nil }
        if case let .record(fields) = value {
            guard fields["material"] == nil else { return nil }
            blur = CGFloat(LoomMaterialRule.clampedBlur(fields["blur"]?.asFiniteDouble ?? fields["value"]?.asFiniteDouble, fallback: 20, limit: Double(limit)))
            saturation = CGFloat(fields["saturation"]?.asFiniteDouble ?? 1)
            brightness = CGFloat(fields["brightness"]?.asFiniteDouble ?? 0)
        } else {
            blur = CGFloat(LoomMaterialRule.clampedBlur(value.asFiniteDouble, fallback: 20, limit: Double(limit)))
            saturation = 1
            brightness = 0
        }
    }

    public var adjustsColor: Bool { saturation != 1 || brightness != 0 }
}
