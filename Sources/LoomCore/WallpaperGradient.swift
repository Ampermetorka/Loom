import CLoomBridge
import Foundation

private extension LoomWallpaperRGB {
    init(_ c: [Float]) {
        self.init(red: c.first ?? 0, green: c.count > 1 ? c[1] : 0, blue: c.count > 2 ? c[2] : 0)
    }
}

public enum LoomWallpaperGradient {
    public static func positions(_ phase: Int) -> [CGPoint] {
        var points = [LoomVectorPoint](repeating: .init(), count: 4)
        loom_wallpaper_phase(Int64(phase), &points, points.count)
        return points.map { CGPoint(x: $0.x, y: $0.y) }
    }

    public static func pixels(width: Int, height: Int, rowBytes: Int, colors: [[Float]], positions: [CGPoint], flipVertical: Bool = false) -> [UInt8] {
        let (count, tooLarge) = rowBytes.multipliedReportingOverflow(by: height)
        guard width > 0, height > 0, rowBytes > 0, !tooLarge else { return [] }
        var bytes = [UInt8](repeating: 0, count: count)
        let stops = colors.map(LoomWallpaperRGB.init), points = positions.map { LoomVectorPoint(x: $0.x, y: $0.y) }
        loom_wallpaper_pixels(width, height, rowBytes, false, flipVertical, stops, points, min(stops.count, points.count), &bytes, count)
        return bytes
    }
}

public enum LoomWallpaperLayout {
    public static func points(size: CGSize, rotation: CGFloat) -> (CGPoint, CGPoint) {
        let line = loom_wallpaper_ends(size.width, size.height, rotation)
        return (CGPoint(x: line.x, y: line.y), CGPoint(x: line.width, y: line.height))
    }
}
