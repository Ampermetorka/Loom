import CLoomBridge
import Foundation

public enum MetalGlassSegmentedLayout {
    public static let fontSize = 13.0

    public static func isSize(_ name: String) -> Bool { controlSize(name: name, advances: []).height > 0 }

    public static func controlSize(name: String, advances: [Double]) -> CGSize {
        let bytes = Array(name.utf8)
        let size = loom_glass_segment_control(bytes, bytes.count, advances, advances.count)
        return CGSize(width: size.width, height: size.height)
    }
}

public enum MetalGlassTintRule {
    public static let lumaWeights: [Double] = [0.2126, 0.7152, 0.0722]
}
