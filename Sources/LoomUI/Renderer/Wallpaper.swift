import Foundation
import LoomCore

typealias WallpaperMotion = LoomWallpaperMotion

extension LoomWallpaperMotion {
    func picture(_ wallpaper: Wallpaper, in frame: CGSize, at time: Double, reducesMotion: Bool = false) -> (picture: Picture, moving: Bool)? {
        picture(colors: wallpaper.colors, phase: wallpaper.plan.phase, duration: wallpaper.duration, in: frame, at: time, reducesMotion: reducesMotion)
    }
}

struct Wallpaper {
    let inks: [Ink]
    let plan: LoomWallpaperPlan
    var duration: Double { plan.duration }
    var pattern: WallpaperPattern? { plan.hasPattern ? plan : nil }

    init?(_ value: Value, _ palette: Palette, maxDuration: Double = LoomMotionLimits.trusted.duration) {
        guard case let .record(g) = value, let plan = LoomWallpaperPlan(g, isDark: palette.isDark, maxDuration: maxDuration, theme: palette.wallpaper) else { return nil }
        inks = (plan.themeColors?.compactMap { Ink($0) } ?? plan.items.map { palette.ink(ColorRef($0), plan.fallback) }).map { $0.opaque(1) }
        self.plan = plan
    }

    var colors: [[Float]] { inks.map { [Float($0.r), Float($0.g), Float($0.b)] } }
}

typealias WallpaperPattern = LoomWallpaperPlan
extension LoomWallpaperPlan {
    var args: LoomWallpaperPatternArgs { pattern }
    var blends: Bool { args.blend }

    func tiles(_ picture: CGSize, in frame: CGRect) -> [CGRect] {
        LoomWallpaperLayout.tileFrames(in: frame, image: args.size ?? picture, tiled: args.tiled, fromBottom: args.fromBottom)
    }
}

extension Painter {
    private func picture(of image: LoomPixelImage) -> (id: UInt32?, size: CGSize)? {
        if themePattern?.image !== image || themePattern?.picture.exists == false { themePattern = OwnedDerivedImage(image.packedPixels, width: UInt32(image.width)).map { (image, $0, turn) } }
        themePattern?.turn = turn
        return themePattern.map { ($0.picture.id, image.pixelSize) }
    }

    func releaseOldPattern() {
        guard let cached = themePattern, let needs = type.patternOwner?.runtime.handle?.observe([.string("needsWallpaper")]) else { return }
        if needs.firstFlag, case let .pattern(image, _, _, _, _)? = palette.wallpaper().mode, image === cached.image { return }
        themePattern = nil
    }

    func themeWallpaperPicture() -> UInt32? {
        guard case let .pattern(image, _, _, _, _)? = palette.wallpaper().mode else { return nil }
        #if LOOM_PORTABLE
        if let screen = Screen.rustResourceOwner, screen.painter === self { type.patternOwner = screen }
        #endif
        return picture(of: image)?.id
    }
}
