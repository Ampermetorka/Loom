import Foundation
import LoomApp; import LoomCore
import LoomGeometry

public enum TableBackgroundMode: Equatable {
    case plain
    case color(color: LoomColor)
    case gradient(colors: [LoomColor], rotation: Int32?)
    case background(image: LoomImage, intensity: Int32?, colors: [LoomColor]?, rotation: Int32?)
    case tiled(image: LoomImage)
    public var hasWallpaper: Bool {
        switch self {
        case .plain, .color: return false
        default: return true
        }
    }
}

public enum LoomWallpaperGradient {
    public static func preview(size: CGSize, colors: [LoomColor], flipVertical: Bool = false) -> LoomPixelImage {
        let (width, height) = LoomRuntimeLimits.bitmap(width: max(1, size.width), height: max(1, size.height), scale: 1, rounding: .towardZero) ?? (1, 1)
        let inks = colors.prefix(4).map { $0.srgbComponents ?? .zero }
        let rowBytes = LoomBitmapPlan.rowBytes(width)
        var pixels = [UInt8](repeating: 0, count: rowBytes * height)
        LoomPixelEffect.mesh.draw(&pixels, width: width, height: height, rowBytes: rowBytes, [flipVertical ? 1 : 0] + inks.flatMap { [$0.x, $0.y, $0.z].map { CGFloat($0) } })
        return LoomBitmap.image(pixels, width: width, height: height, bytesPerRow: rowBytes, space: LoomRasterSpace.sRGB)!
    }
}

public extension LoomPictureDrawing {
    mutating func drawBackground(_ mode: TableBackgroundMode, isDark: Bool, bubbled: Bool) {
        switch mode {
        case let .background(image, intensity, colors, rotation):
            let colors = colors ?? []
            draw(LoomWallpaperStep.background(image.size, colors: colors.count, intensity: intensity, rotation: rotation, isDark: isDark, in: size), colors: colors, picture: image.cgImage)
        case let .color(color):
            fill(bounds, color)
        case let .gradient(colors, rotation):
            if bubbled { draw(LoomWallpaperStep.gradient(colors: colors.count, rotation: rotation, in: size), colors: colors, picture: nil) }
        case .plain, .tiled:
            break
        }
    }

    private mutating func draw(_ steps: [LoomWallpaperStep], colors: [LoomColor], picture: LoomPixelImage?) {
        isolated { drawing in
            for step in steps {
                switch step {
                case let .cutOut(frame):
                    drawing.clear(frame)
                    drawing.fill(frame, .black)
                    guard let picture else { return }
                    drawing.clip(to: frame, mask: picture)
                case .color:
                    drawing.fill(drawing.bounds, colors[0])
                case let .mesh(frame, pixels):
                    let preview = LoomWallpaperGradient.preview(size: pixels, colors: colors)
                    drawing.draw(preview, in: frame)
                case let .ramp(angle):
                    drawing.fillGradient(colors.reversed(), in: drawing.bounds, angle: angle)
                case let .picture(frame, softLight):
                    guard let picture else { continue }
                    drawing.draw(picture, in: frame, blend: softLight == nil ? .normal : .softLight, opacity: softLight ?? 1)
                }
            }
        }
    }
}
