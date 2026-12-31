public enum LoomBlendMode: String, CaseIterable, Equatable, Sendable {
    case multiply
    case screen
    case overlay
    case darken
    case lighten
    case colorDodge
    case colorBurn
    case softLight
    case hardLight
    case difference
    case exclusion
    case hue
    case saturation
    case color
    case luminosity
    case linearBurn
    case linearDodge
    case subtract
    case divide
    case sourceAtop
    case sourceIn
    case sourceOut
    case sourceOver

    public static let suffix = "BlendMode"
    public static let animationAliases: [String: String] = ["plusL": "linearDodge", "plusD": "linearBurn"]
    public static let modeNames: [String] = allCases.filter { !$0.rawValue.hasPrefix("source") }.map(\.rawValue)

    public static func desktopMode(_ name: String) -> (index: Int, linear: Bool)? {
        let mapped = animationAliases[name] ?? (name.hasSuffix(suffix) ? String(name.dropLast(suffix.count)) : nil)
        guard let index = modeNames.firstIndex(of: mapped ?? name) else { return nil }
        return (index + 1, mapped == nil)
    }

    public static func desktopLayerFilter(_ filter: String?) -> (index: Int, linear: Bool)? {
        guard let filter, filter.hasPrefix("plus") || filter.hasSuffix(suffix) else { return nil }
        return desktopMode(filter)
    }
}
