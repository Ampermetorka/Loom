import Foundation

public struct LoomToken: Equatable {
    public enum Kind: UInt32 {
        case keyword, view, identifier, number, string, symbol, comment, enumCase, binding, interpolation
    }
    public let kind: Kind
    public let range: NSRange
}

package struct LoomTokenPage {
    package let start: Int
    package let tokens: [LoomToken]

    package func joined(with next: LoomTokenPage) -> LoomTokenPage {
        LoomTokenPage(start: start, tokens: tokens + next.tokens.map { LoomToken(kind: $0.kind, range: NSRange(location: $0.range.location + next.start - start, length: $0.range.length)) })
    }
}

public struct LoomDiagnostic: Equatable {
    public let message: String
    public let line, column: Int
    public let range: NSRange
}

public enum LoomSyntax {
    public static let views: [String] = ["VStack", "HStack", "ZStack", "Text", "Image", "Spacer", "Divider", "Button", "Toggle", "TextField", "SearchField", "TokenField", "Slider", "Progress", "ScrollView", "Pager", "List", "LazyGrid", "Grid", "Rect", "Circle", "Path", "MetalView", "Group", "Wrap", "Spinner", "StepSlider", "Media", "Scene3D", "Particles", "Segments", "ViewThatFits", "RadialProgress", "InfiniteProgress", "VoiceBlob", "PieChart", "Chart", "ChartPreview", "ChartLegend", "Svg", "Span", "Physics", "Mesh", "Light", "Voxels", "Terrain", "Model", "GlyphGrass", "Particles3D", "Emitter3D", "Sprites3D", "NavGrid", "Panel3D", "FireTimer", "TimePicker", "ColorPicker", "CodeField", "KeyEntry", "GlassWave"]
}
