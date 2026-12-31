import Foundation; import LoomApp; import LoomCore

public enum LoomWallpaperMode: Equatable {
    case color(LoomColor)
    case gradient([LoomColor], rotation: CGFloat)
    case pattern(LoomPixelImage, size: CGSize, colors: [LoomColor], intensity: CGFloat, rotation: CGFloat)

    package static func packet(_ shown: (mode: LoomWallpaperMode?, phase: Int)) -> Value {
        let parts: (kind: Int, colors: [LoomColor], intensity: CGFloat, rotation: CGFloat, size: CGSize)
        switch shown.mode {
        case nil: return .null
        case let .color(color): parts = (0, [color], 50, 0, .zero)
        case let .gradient(colors, rotation): parts = (1, colors, 50, rotation, .zero)
        case let .pattern(_, size, colors, intensity, rotation): parts = (2, colors, intensity, rotation, size)
        }
        let colors = parts.colors.map { color in Value.list((color.srgbComponents.map { [$0.x, $0.y, $0.z, $0.w] } ?? [0, 0, 0, 1]).map { .double(min(1, max(0, $0))) }) }
        return .list([.int(parts.kind), .int(shown.phase), .double(Double(parts.rotation)), .double(Double(parts.intensity)),
                      .double(Double(parts.size.width)), .double(Double(parts.size.height)), .list(colors)])
    }
}
