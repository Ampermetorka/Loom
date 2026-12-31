import Foundation

public enum MetalGlassSegmentedLayout {
    public static let fontSize = 13.0
    public static func isSize(_ name: String) -> Bool { controlSize(name: name, advances: []).height > 0 }
    public static func controlSize(name: String, advances: [Double]) -> CGSize {
        let (h, inset, pad): (Double, Double, Double) = switch name.lowercased() {
        case "xl", "extralarge", "x-large", "unified": (36, 4, 7)
        case "l", "large", "expanded": (28, 2, 6)
        case "r", "regular", "compact", "unifiedcompact": (24, 2, 5)
        default: (0, 0, 0)
        }
        guard h > 0 else { return .zero }
        let x = advances.reduce(inset) { $0 + (max(h - 2 * inset, ceil($1 * 2) / 2 + 2 + 2 * pad) + 5) }
        return CGSize(width: advances.isEmpty ? 2 * inset : x - 5 + inset, height: h)
    }
}
public enum MetalGlassTintRule { public static let lumaWeights: [Double] = [0.2126, 0.7152, 0.0722] }
