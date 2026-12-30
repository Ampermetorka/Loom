import CLoomHost
import PlatformServices

package enum HostWindowIcon {
    package static var fallback: PlatformApplicationIcon?

    package static func show(_ icon: PlatformApplicationIcon?) {
        #if os(Linux) || os(Windows)
        let image = (icon ?? fallback).flatMap { $0.bitmap(pixelSize: $0.size) }
        let pixels = [UInt8](image.flatMap { $0.pixels(width: $0.width, height: $0.height, colorSpace: .sRGB) }?.premultipliedRGBA ?? .init())
        loom_window_icon(UInt32(image?.width ?? 0), UInt32(image?.height ?? 0), pixels, pixels.count)
        #endif
    }
}
