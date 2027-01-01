import CLoomBridge
import Foundation

private extension LoomWallpaperRGB {
    init(_ c: [Float]) {
        self.init(red: c.first ?? 0, green: c.count > 1 ? c[1] : 0, blue: c.count > 2 ? c[2] : 0)
    }
}

public enum LoomWallpaperGradient {
    public static func pixels(width: Int, height: Int, rowBytes: Int, colors: [[Float]], flipVertical: Bool = false) -> [UInt8] {
        let (count, tooLarge) = rowBytes.multipliedReportingOverflow(by: height)
        guard width > 0, height > 0, rowBytes > 0, !tooLarge else { return [] }
        var bytes = [UInt8](repeating: 0, count: count)
        let stops = colors.map(LoomWallpaperRGB.init)
        loom_wallpaper_pixels(width, height, rowBytes, flipVertical, stops, stops.count, &bytes, count)
        return bytes
    }
}
