import LoomCore

struct ThemeBits: OptionSet {
    let rawValue: UInt16
}

public struct LoomRecolorResult {
    public var layers = 0
    public var properties = 0
    public var reshaped = 0
}

extension ColorRef {
    var isLiteral: Bool {
        switch self {
        case .rgba: return true
        case let .alpha(base, _), let .fixed(base, _): return base.isLiteral
        case let .mix(a, b, _), let .mixColors(a, b, _), let .mixHSB(a, b, _): return a.isLiteral && b.isLiteral
        case .token, .themed, .shade: return false
        }
    }
}

protocol LoomThemeBoundLayer: AnyObject {
}

final class LoomThemeBindings<Layer: LoomThemeBoundLayer> {
    let slots: [Layer?] = []
}
